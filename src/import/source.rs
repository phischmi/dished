//! An Instagram export as a ZIP file or as an unpacked folder. Blocking I/O:
//! use it from `spawn_blocking`.

use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};

use super::instagram::{is_posts_file, safe_uri};

pub enum Source {
    Zip {
        archive: zip::ZipArchive<File>,
        /// Entry name → index.
        names: HashMap<String, usize>,
        /// Prefix of the export root inside the archive (e.g. a top folder),
        /// learned from the first media path that needed one.
        prefix: Option<String>,
    },
    Dir {
        root: PathBuf,
        prefix: Option<String>,
    },
}

/// Largest file read from an export (posts lists and photos).
const MAX_ENTRY: u64 = 64 * 1024 * 1024;

impl Source {
    pub fn open(path: &Path) -> Result<Source> {
        if path.is_dir() {
            return Ok(Source::Dir {
                root: path.to_path_buf(),
                prefix: None,
            });
        }
        let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let archive = zip::ZipArchive::new(file).context("not a readable ZIP file")?;
        let names = (0..archive.len())
            .filter_map(|i| {
                archive
                    .name_for_index(i)
                    .and_then(|n| n.ok())
                    .map(|n| (n.to_string(), i))
            })
            .collect();
        Ok(Source::Zip {
            archive,
            names,
            prefix: None,
        })
    }

    /// Paths of all posts lists, sorted.
    pub fn posts_files(&self) -> Vec<String> {
        let mut out: Vec<String> = match self {
            Source::Zip { names, .. } => names
                .keys()
                .filter(|n| !n.ends_with('/') && is_posts_file(n))
                .cloned()
                .collect(),
            Source::Dir { root, .. } => {
                let mut found = Vec::new();
                walk(root, root, 0, &mut found);
                found
            }
        };
        out.sort();
        out
    }

    /// Read a file by its path inside the export (as listed or as a media
    /// `uri`). Media paths are relative to the export root, which may sit
    /// in a folder of the archive; that folder is found once and reused.
    pub fn read(&mut self, path: &str) -> Result<Vec<u8>> {
        if !safe_uri(path) {
            bail!("unsafe path {path}");
        }
        match self {
            Source::Zip {
                archive,
                names,
                prefix,
            } => {
                let idx = match names.get(path) {
                    Some(i) => *i,
                    None => {
                        let pre = match prefix {
                            Some(p) => p.clone(),
                            None => {
                                let suffix = format!("/{path}");
                                let Some(full) = names.keys().find(|n| n.ends_with(&suffix)) else {
                                    bail!("missing in export: {path}");
                                };
                                let p = full[..full.len() - path.len()].to_string();
                                *prefix = Some(p.clone());
                                p
                            }
                        };
                        *names
                            .get(&format!("{pre}{path}"))
                            .with_context(|| format!("missing in export: {path}"))?
                    }
                };
                let entry = archive.by_index(idx)?;
                if entry.size() > MAX_ENTRY {
                    bail!("too large: {path}");
                }
                let mut buf = Vec::with_capacity(entry.size() as usize);
                entry.take(MAX_ENTRY + 1).read_to_end(&mut buf)?;
                Ok(buf)
            }
            Source::Dir { root, prefix } => {
                let direct = root.join(path);
                let file = if direct.is_file() {
                    direct
                } else {
                    let pre = match prefix {
                        Some(p) => p.clone(),
                        None => {
                            // One level of top folder, as when a ZIP was
                            // unpacked into a folder of its own name.
                            let found = std::fs::read_dir(&*root)?
                                .flatten()
                                .filter(|e| e.path().is_dir())
                                .find(|e| e.path().join(path).is_file())
                                .with_context(|| format!("missing in export: {path}"))?;
                            let p = format!("{}/", found.file_name().to_string_lossy());
                            *prefix = Some(p.clone());
                            p
                        }
                    };
                    root.join(format!("{pre}{path}"))
                };
                let meta = std::fs::symlink_metadata(&file)
                    .with_context(|| format!("missing in export: {path}"))?;
                if !meta.is_file() || meta.len() > MAX_ENTRY {
                    bail!("not a regular file or too large: {path}");
                }
                Ok(std::fs::read(&file)?)
            }
        }
    }
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            walk(root, &p, depth + 1, out);
        } else if ft.is_file()
            && let Ok(rel) = p.strip_prefix(root)
        {
            let rel = rel.to_string_lossy().replace('\\', "/");
            if is_posts_file(&rel) {
                out.push(rel);
            }
        }
    }
}
