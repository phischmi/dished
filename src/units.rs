//! Units, shopping categories and ingredient lines.
//!
//! Units are a closed list ([`Unit`]). Free text such as "EL", "Esslöffel",
//! "tbsp" or "dl" is mapped onto it by [`parse_unit`], which also returns a
//! factor (1 dl = 100 ml). Mass and volume convert within their family
//! (g ↔ kg, ml ↔ l) so the shopping list can add them up.

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! closed_enum {
    ($(#[$m:meta])* $name:ident { $($variant:ident => $code:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// Stable code, as stored in the database and used in forms and MCP.
            pub fn code(self) -> &'static str {
                match self { $($name::$variant => $code),+ }
            }

            pub fn from_code(s: &str) -> Option<$name> {
                match s { $($code => Some($name::$variant),)+ _ => None }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.code())
            }
        }
    };
}

closed_enum!(
    /// Normalised unit of an ingredient quantity.
    Unit {
        G => "g",
        Kg => "kg",
        Ml => "ml",
        L => "l",
        Tsp => "tsp",
        Tbsp => "tbsp",
        Cup => "cup",
        Piece => "piece",
        Pinch => "pinch",
        Can => "can",
        Jar => "jar",
        Pack => "pack",
        Bunch => "bunch",
        Clove => "clove",
        Slice => "slice",
        Sprig => "sprig",
        Handful => "handful",
        None => "none",
    }
);

closed_enum!(
    /// Section of the shop an ingredient is found in.
    Category {
        Produce => "produce",
        Dairy => "dairy",
        MeatFish => "meat_fish",
        DryGoods => "dry_goods",
        Spices => "spices",
        Frozen => "frozen",
        Other => "other",
    }
);

/// Units that convert into each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Mass,
    Volume,
    /// Only adds up with the very same unit.
    Own(Unit),
}

impl Unit {
    pub fn family(self) -> Family {
        match self {
            Unit::G | Unit::Kg => Family::Mass,
            Unit::Ml | Unit::L => Family::Volume,
            u => Family::Own(u),
        }
    }

    /// Size in the family's base unit (g or ml); 1 for the others.
    pub fn base_factor(self) -> f64 {
        match self {
            Unit::Kg | Unit::L => 1000.0,
            _ => 1.0,
        }
    }
}

/// Free-text unit → normalised unit and the factor to multiply the quantity
/// with (e.g. "dl" → ml × 100). Case and a trailing dot are ignored. `None`
/// if the word is not a unit.
pub fn parse_unit(s: &str) -> Option<(Unit, f64)> {
    let w = s.trim().trim_end_matches('.').to_lowercase();
    let u = match w.as_str() {
        "" | "none" | "-" => (Unit::None, 1.0),
        "g" | "gr" | "gramm" | "gram" | "grams" | "gramme" => (Unit::G, 1.0),
        "mg" => (Unit::G, 0.001),
        "kg" | "kilo" | "kilogramm" | "kilogram" | "kilograms" => (Unit::Kg, 1.0),
        "ml" | "milliliter" | "millilitre" | "milliliters" => (Unit::Ml, 1.0),
        "cl" | "zentiliter" => (Unit::Ml, 10.0),
        "dl" | "deziliter" => (Unit::Ml, 100.0),
        "l" | "liter" | "litre" | "liters" | "litres" => (Unit::L, 1.0),
        "tl" | "tsp" | "teelöffel" | "teaspoon" | "teaspoons" => (Unit::Tsp, 1.0),
        "el" | "tbsp" | "esslöffel" | "eßlöffel" | "tablespoon" | "tablespoons" => {
            (Unit::Tbsp, 1.0)
        }
        "tasse" | "tassen" | "cup" | "cups" => (Unit::Cup, 1.0),
        "stück" | "stk" | "st" | "piece" | "pieces" | "pc" | "pcs" => (Unit::Piece, 1.0),
        "prise" | "prisen" | "pinch" | "pinches" => (Unit::Pinch, 1.0),
        "dose" | "dosen" | "can" | "cans" | "tin" | "tins" => (Unit::Can, 1.0),
        "glas" | "gläser" | "jar" | "jars" => (Unit::Jar, 1.0),
        "packung" | "packungen" | "pck" | "pkg" | "päckchen" | "pack" | "packs" | "packet"
        | "package" | "beutel" => (Unit::Pack, 1.0),
        "bund" | "bunch" | "bunches" => (Unit::Bunch, 1.0),
        "zehe" | "zehen" | "knoblauchzehe" | "knoblauchzehen" | "clove" | "cloves" => {
            (Unit::Clove, 1.0)
        }
        "scheibe" | "scheiben" | "slice" | "slices" => (Unit::Slice, 1.0),
        "zweig" | "zweige" | "stängel" | "sprig" | "sprigs" => (Unit::Sprig, 1.0),
        "handvoll" | "handful" | "handfuls" => (Unit::Handful, 1.0),
        _ => return Option::None,
    };
    Some(u)
}

/// A quantity with its unit, for adding up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Amount {
    pub quantity: f64,
    pub unit: Unit,
}

impl Amount {
    /// Add `other` if the units are compatible; the result is in the larger
    /// unit once it reaches 1000 g / 1000 ml.
    pub fn combine(self, other: Amount) -> Option<Amount> {
        if self.unit.family() != other.unit.family() {
            return Option::None;
        }
        let base =
            self.quantity * self.unit.base_factor() + other.quantity * other.unit.base_factor();
        Some(Amount::from_base(base, self.unit))
    }

    /// Express a base quantity (g, ml, or the unit itself) in a readable unit.
    fn from_base(base: f64, like: Unit) -> Amount {
        match like.family() {
            Family::Mass if base >= 1000.0 => Amount {
                quantity: base / 1000.0,
                unit: Unit::Kg,
            },
            Family::Mass => Amount {
                quantity: base,
                unit: Unit::G,
            },
            Family::Volume if base >= 1000.0 => Amount {
                quantity: base / 1000.0,
                unit: Unit::L,
            },
            Family::Volume => Amount {
                quantity: base,
                unit: Unit::Ml,
            },
            Family::Own(u) => Amount {
                quantity: base,
                unit: u,
            },
        }
    }

    /// Readable form: whole numbers for g/ml, otherwise up to two decimals.
    pub fn normalized(self) -> Amount {
        Amount::from_base(self.quantity * self.unit.base_factor(), self.unit)
    }
}

/// An ingredient line split into its parts.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedLine {
    pub quantity: Option<f64>,
    pub unit: Unit,
    pub name: String,
    pub note: String,
}

/// Parse a number: "2", "2,5", "1.5", "½", "1 ½", "1/2", "2-3" (→ upper
/// bound is ignored, the lower one counts). Returns the value and the rest.
fn take_quantity(s: &str) -> (Option<f64>, &str) {
    fn vulgar(c: char) -> Option<f64> {
        Some(match c {
            '½' => 0.5,
            '⅓' => 1.0 / 3.0,
            '⅔' => 2.0 / 3.0,
            '¼' => 0.25,
            '¾' => 0.75,
            '⅛' => 0.125,
            _ => return Option::None,
        })
    }
    let s = s.trim_start();
    let mut chars = s.char_indices().peekable();
    let mut end = 0;
    let mut num = String::new();
    while let Some(&(i, c)) = chars.peek() {
        if c.is_ascii_digit() || c == '.' || c == ',' || c == '/' {
            num.push(if c == ',' { '.' } else { c });
            end = i + c.len_utf8();
            chars.next();
        } else {
            break;
        }
    }
    let mut value = if num.is_empty() {
        Option::None
    } else if let Some((a, b)) = num.split_once('/') {
        match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(a), Ok(b)) if b != 0.0 => Some(a / b),
            _ => return (Option::None, s),
        }
    } else {
        match num.trim_end_matches('.').parse::<f64>() {
            Ok(v) => Some(v),
            Err(_) => return (Option::None, s),
        }
    };
    // "1 ½" or "½"
    let rest = &s[end..];
    let trimmed = rest.trim_start();
    if let Some(c) = trimmed.chars().next()
        && let Some(f) = vulgar(c)
        && (value.is_none() || rest.len() - trimmed.len() <= 1)
    {
        value = Some(value.unwrap_or(0.0) + f);
        end = s.len() - trimmed.len() + c.len_utf8();
    }
    let mut rest = &s[end..];
    // A range "2-3" or "2 – 3": keep the first value, drop the rest.
    if value.is_some() {
        let r = rest.trim_start();
        if let Some(r2) = r.strip_prefix(['-', '–', '—'])
            && r2.trim_start().starts_with(|c: char| c.is_ascii_digit())
        {
            let (_, after) = take_quantity(r2);
            rest = after;
        }
    }
    (value.filter(|v| v.is_finite() && *v >= 0.0), rest)
}

/// Split "200 g Mehl (gesiebt)", "1 EL Olivenöl, extra vergine",
/// "2 Knoblauchzehen", "Salz und Pfeffer" into quantity, unit, name, note.
///
/// A note is what follows the first comma or stands in brackets. Counted
/// things without a unit ("3 Eier") get [`Unit::Piece`]; a unit glued to the
/// number ("200g") is recognised too.
pub fn parse_line(line: &str) -> Option<ParsedLine> {
    let line = line.trim().trim_start_matches(['-', '*', '•', '·']).trim();
    if line.is_empty() {
        return Option::None;
    }
    let (quantity, rest) = take_quantity(line);
    let rest = rest.trim_start();
    // The unit is the next word – or glued letters after the number.
    let mut implied_name = "";
    let (unit, factor, rest) = {
        let word_end = rest
            .find(|c: char| c.is_whitespace() || c == ',' || c == '(')
            .unwrap_or(rest.len());
        let word = &rest[..word_end];
        let after = rest[word_end..].trim_start();
        let name_follows = after.chars().next().is_some_and(|c| c != ',' && c != '(');
        match parse_unit(word) {
            // "2 Knoblauchzehen": unit and name in one word.
            Some((u, f)) if word.to_lowercase().starts_with("knoblauch") => {
                implied_name = "Knoblauch";
                (u, f, after)
            }
            // A unit needs a quantity and a name after it ("1 Dose" alone is a can as thing).
            Some((u, f)) if !word.is_empty() && quantity.is_some() && name_follows => (u, f, after),
            // "200 g" without a name is no ingredient.
            Some((u, _)) if quantity.is_some() && !name_follows && u.family() != Family::Own(u) => {
                return Option::None;
            }
            _ if quantity.is_some() => (Unit::Piece, 1.0, rest),
            _ => (Unit::None, 1.0, rest),
        }
    };
    let quantity = quantity.map(|q| q * factor);

    // Note: text in brackets and after the first comma.
    let mut name = rest.to_string();
    let mut notes = Vec::new();
    while let (Some(a), Some(b)) = (name.find('('), name.find(')')) {
        if b < a {
            break;
        }
        let inner = name[a + 1..b].trim().to_string();
        if !inner.is_empty() {
            notes.push(inner);
        }
        name.replace_range(a..=b, " ");
    }
    if let Some((n, note)) = name.split_once(',') {
        let note = note.trim().to_string();
        name = n.to_string();
        if !note.is_empty() {
            notes.insert(0, note);
        }
    }
    let mut name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        name = implied_name.to_string();
    }
    if name.is_empty() {
        return Option::None;
    }
    Some(ParsedLine {
        quantity,
        unit: if quantity.is_none() && unit == Unit::Piece {
            Unit::None
        } else {
            unit
        },
        name,
        note: notes.join(", "),
    })
}

/// Key for "the same ingredient": lower case, single spaces.
pub fn name_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Whether `name` is on the staple list: case-insensitive, the whole name or
/// one of its words, so "Pfeffer" matches "schwarzer Pfeffer" but "Öl" does
/// not match "Olivenöl".
pub fn is_staple(name: &str, staples: &[String]) -> bool {
    let key = name_key(name);
    staples.iter().any(|s| {
        let s = name_key(s);
        !s.is_empty() && (key == s || key.split(' ').any(|w| w == s))
    })
}

/// Best guess of the shop section for an ingredient name (German and
/// English keywords). Only a starting point: the form and the import let
/// you change it.
pub fn guess_category(name: &str) -> Category {
    const RULES: &[(Category, &[&str])] = &[
        (
            Category::Frozen,
            &["tiefkühl", "tk-", "gefroren", "frozen", "eiswürfel"],
        ),
        (
            Category::Spices,
            &[
                "salz",
                "pfeffer",
                "paprikapulver",
                "curry",
                "kreuzkümmel",
                "kümmel",
                "zimt",
                "muskat",
                "oregano",
                "thymian getrocknet",
                "chiliflocken",
                "chilipulver",
                "kurkuma",
                "lorbeer",
                "nelke",
                "gewürz",
                "garam masala",
                "vanille",
                "brühe",
                "fond",
                "salt",
                "pepper",
                "cumin",
                "cinnamon",
                "nutmeg",
                "paprika powder",
                "spice",
                "stock",
                "bouillon",
            ],
        ),
        (
            Category::Dairy,
            &[
                "milch",
                "sahne",
                "butter",
                "käse",
                "joghurt",
                "quark",
                "schmand",
                "crème",
                "creme fraiche",
                "mozzarella",
                "parmesan",
                "feta",
                "ricotta",
                "mascarpone",
                "ei",
                "eier",
                "eigelb",
                "eiweiß",
                "milk",
                "cream",
                "cheese",
                "yogurt",
                "yoghurt",
                "egg",
                "eggs",
            ],
        ),
        (
            Category::MeatFish,
            &[
                "fleisch",
                "hähnchen",
                "huhn",
                "hühnchen",
                "pute",
                "rind",
                "schwein",
                "hack",
                "speck",
                "schinken",
                "wurst",
                "salami",
                "chorizo",
                "lachs",
                "thunfisch",
                "garnele",
                "shrimps",
                "fisch",
                "lamm",
                "chicken",
                "beef",
                "pork",
                "bacon",
                "ham",
                "salmon",
                "tuna",
                "prawn",
                "shrimp",
                "fish",
                "lamb",
                "sausage",
            ],
        ),
        (
            Category::DryGoods,
            &[
                "mehl",
                "zucker",
                "reis",
                "nudel",
                "pasta",
                "spaghetti",
                "penne",
                "linguine",
                "tagliatelle",
                "lasagne",
                "couscous",
                "bulgur",
                "quinoa",
                "linsen",
                "kichererbsen",
                "bohnen aus der dose",
                "haferflocken",
                "backpulver",
                "natron",
                "hefe",
                "essig",
                "öl",
                "olivenöl",
                "rapsöl",
                "sonnenblumenöl",
                "sojasauce",
                "sojasoße",
                "tomatenmark",
                "passierte tomaten",
                "dosentomaten",
                "kokosmilch",
                "brühe",
                "nüsse",
                "mandeln",
                "pinienkerne",
                "sesam",
                "honig",
                "senf",
                "brot",
                "toast",
                "panko",
                "semmelbrösel",
                "flour",
                "sugar",
                "rice",
                "noodle",
                "lentil",
                "chickpea",
                "oil",
                "vinegar",
                "soy sauce",
                "coconut milk",
                "bread",
                "honey",
                "mustard",
            ],
        ),
        (
            Category::Produce,
            &[
                "zwiebel",
                "knoblauch",
                "tomate",
                "kartoffel",
                "möhre",
                "karotte",
                "paprika",
                "zucchini",
                "aubergine",
                "gurke",
                "salat",
                "spinat",
                "brokkoli",
                "blumenkohl",
                "kohl",
                "lauch",
                "porree",
                "sellerie",
                "pilz",
                "champignon",
                "kürbis",
                "süßkartoffel",
                "ingwer",
                "chili",
                "zitrone",
                "limette",
                "apfel",
                "birne",
                "banane",
                "beere",
                "avocado",
                "petersilie",
                "basilikum",
                "koriander",
                "schnittlauch",
                "minze",
                "rosmarin",
                "thymian",
                "dill",
                "frühlingszwiebel",
                "schalotte",
                "rucola",
                "mais",
                "erbsen",
                "bohnen",
                "radieschen",
                "rote bete",
                "fenchel",
                "spargel",
                "onion",
                "garlic",
                "tomato",
                "potato",
                "carrot",
                "pepper",
                "lemon",
                "lime",
                "apple",
                "parsley",
                "basil",
                "coriander",
                "cilantro",
                "ginger",
                "mushroom",
                "spinach",
            ],
        ),
    ];
    let key = name_key(name);
    let words: Vec<&str> = key.split(|c: char| !c.is_alphanumeric()).collect();
    // Whole words first ("ei" must not match "eisbergsalat"), then parts of
    // compounds ("Cherrytomaten" → tomate).
    for whole in [true, false] {
        for (cat, keys) in RULES {
            let hit = keys.iter().any(|k| {
                if whole {
                    words.contains(k) || (!k.chars().all(char::is_alphanumeric) && key.contains(k))
                } else {
                    k.chars().count() >= 4 && key.contains(k)
                }
            });
            if hit {
                return *cat;
            }
        }
    }
    Category::Other
}

/// Scale a quantity for `to` servings of a recipe made for `from`.
pub fn scale(q: Option<f64>, from: i64, to: i64) -> Option<f64> {
    if from <= 0 || to <= 0 {
        return q;
    }
    q.map(|q| q * to as f64 / from as f64)
}

/// A quantity for display: "200", "1.5", "0.33"; fractions of spoons and
/// pieces as ½, ¼, ¾ where they fit.
pub fn format_quantity(q: f64, unit: Unit) -> String {
    let rounded = match unit {
        Unit::G | Unit::Ml if q >= 10.0 => q.round(),
        _ => (q * 100.0).round() / 100.0,
    };
    if !matches!(unit, Unit::G | Unit::Ml | Unit::Kg | Unit::L) {
        let whole = rounded.trunc();
        let frac = rounded - whole;
        let sym = [(0.25, "¼"), (0.5, "½"), (0.75, "¾")]
            .iter()
            .find(|(v, _)| (frac - v).abs() < 0.01)
            .map(|(_, s)| *s);
        if let Some(sym) = sym {
            return if whole == 0.0 {
                sym.to_string()
            } else {
                format!("{whole}{sym}")
            };
        }
    }
    let s = format!("{rounded:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> (Option<f64>, Unit, String, String) {
        let l = parse_line(s).unwrap();
        (l.quantity, l.unit, l.name, l.note)
    }

    #[test]
    fn units_from_free_text() {
        assert_eq!(parse_unit("EL"), Some((Unit::Tbsp, 1.0)));
        assert_eq!(parse_unit("TL."), Some((Unit::Tsp, 1.0)));
        assert_eq!(parse_unit("Esslöffel"), Some((Unit::Tbsp, 1.0)));
        assert_eq!(parse_unit("tbsp"), Some((Unit::Tbsp, 1.0)));
        assert_eq!(parse_unit("dl"), Some((Unit::Ml, 100.0)));
        assert_eq!(parse_unit("Prise"), Some((Unit::Pinch, 1.0)));
        assert_eq!(parse_unit("Dose"), Some((Unit::Can, 1.0)));
        assert_eq!(parse_unit("Zehen"), Some((Unit::Clove, 1.0)));
        assert_eq!(parse_unit("Bund"), Some((Unit::Bunch, 1.0)));
        assert_eq!(parse_unit("Mehl"), Option::None);
        for u in Unit::ALL {
            assert_eq!(parse_unit(u.code()).map(|x| x.0), Some(*u), "{u}");
            assert_eq!(Unit::from_code(u.code()), Some(*u));
        }
        for c in Category::ALL {
            assert_eq!(Category::from_code(c.code()), Some(*c));
        }
    }

    #[test]
    fn ingredient_lines() {
        assert_eq!(
            p("200 g Mehl"),
            (Some(200.0), Unit::G, "Mehl".into(), "".into())
        );
        assert_eq!(
            p("200g Mehl (gesiebt)"),
            (Some(200.0), Unit::G, "Mehl".into(), "gesiebt".into())
        );
        assert_eq!(
            p("1 EL Olivenöl, extra vergine"),
            (
                Some(1.0),
                Unit::Tbsp,
                "Olivenöl".into(),
                "extra vergine".into()
            )
        );
        assert_eq!(
            p("3 Eier"),
            (Some(3.0), Unit::Piece, "Eier".into(), "".into())
        );
        assert_eq!(
            p("½ Bund Petersilie"),
            (Some(0.5), Unit::Bunch, "Petersilie".into(), "".into())
        );
        assert_eq!(
            p("1 ½ TL Salz"),
            (Some(1.5), Unit::Tsp, "Salz".into(), "".into())
        );
        assert_eq!(
            p("2-3 Knoblauchzehen"),
            (Some(2.0), Unit::Clove, "Knoblauch".into(), "".into())
        );
        assert_eq!(
            p("2 Zehen Knoblauch, gehackt"),
            (Some(2.0), Unit::Clove, "Knoblauch".into(), "gehackt".into())
        );
        assert_eq!(
            p("1 Dose"),
            (Some(1.0), Unit::Piece, "Dose".into(), "".into())
        );
        assert_eq!(
            p("0,5 l Milch"),
            (Some(0.5), Unit::L, "Milch".into(), "".into())
        );
        assert_eq!(
            p("2 dl Sahne"),
            (Some(200.0), Unit::Ml, "Sahne".into(), "".into())
        );
        assert_eq!(
            p("Salz und Pfeffer"),
            (None, Unit::None, "Salz und Pfeffer".into(), "".into())
        );
        assert_eq!(
            p("- 1/2 Zitrone, Saft davon"),
            (
                Some(0.5),
                Unit::Piece,
                "Zitrone".into(),
                "Saft davon".into()
            )
        );
        assert_eq!(
            p("1 Prise Zucker"),
            (Some(1.0), Unit::Pinch, "Zucker".into(), "".into())
        );
        assert!(parse_line("   ").is_none());
        assert!(parse_line("200 g").is_none());
    }

    #[test]
    fn adding_amounts() {
        let a = Amount {
            quantity: 800.0,
            unit: Unit::G,
        };
        let b = Amount {
            quantity: 0.5,
            unit: Unit::Kg,
        };
        assert_eq!(
            a.combine(b),
            Some(Amount {
                quantity: 1.3,
                unit: Unit::Kg
            })
        );
        let ml = Amount {
            quantity: 250.0,
            unit: Unit::Ml,
        };
        assert_eq!(
            ml.combine(ml),
            Some(Amount {
                quantity: 500.0,
                unit: Unit::Ml
            })
        );
        assert_eq!(a.combine(ml), Option::None, "mass and volume do not add up");
        let tbsp = Amount {
            quantity: 1.0,
            unit: Unit::Tbsp,
        };
        assert_eq!(
            tbsp.combine(tbsp),
            Some(Amount {
                quantity: 2.0,
                unit: Unit::Tbsp
            })
        );
        assert_eq!(
            tbsp.combine(Amount {
                quantity: 1.0,
                unit: Unit::Tsp
            }),
            Option::None
        );
        assert_eq!(
            Amount {
                quantity: 1500.0,
                unit: Unit::Ml
            }
            .normalized(),
            Amount {
                quantity: 1.5,
                unit: Unit::L
            }
        );
    }

    #[test]
    fn staples_and_scaling() {
        let staples = vec!["Salz".to_string(), "Pfeffer".to_string(), "Öl".to_string()];
        assert!(is_staple("salz", &staples));
        assert!(is_staple("schwarzer Pfeffer", &staples));
        assert!(!is_staple("Olivenöl", &staples));
        assert!(!is_staple("Salzbrezel", &staples));
        assert_eq!(scale(Some(200.0), 4, 2), Some(100.0));
        assert_eq!(scale(None, 4, 2), None);
        assert_eq!(scale(Some(1.0), 0, 2), Some(1.0));
    }

    #[test]
    fn categories_are_guessed() {
        assert_eq!(guess_category("Cherrytomaten"), Category::Produce);
        assert_eq!(guess_category("Eier"), Category::Dairy);
        assert_eq!(guess_category("Eisbergsalat"), Category::Produce);
        assert_eq!(guess_category("Hähnchenbrust"), Category::MeatFish);
        assert_eq!(guess_category("Spaghetti"), Category::DryGoods);
        assert_eq!(guess_category("Salz"), Category::Spices);
        assert_eq!(guess_category("TK-Erbsen"), Category::Frozen);
        assert_eq!(guess_category("Schokolade"), Category::Other);
    }

    #[test]
    fn quantities_for_display() {
        assert_eq!(format_quantity(200.0, Unit::G), "200");
        assert_eq!(format_quantity(133.333, Unit::G), "133");
        assert_eq!(format_quantity(1.5, Unit::Kg), "1.5");
        assert_eq!(format_quantity(0.5, Unit::Tbsp), "½");
        assert_eq!(format_quantity(1.25, Unit::Piece), "1¼");
        assert_eq!(format_quantity(0.333, Unit::Tsp), "0.33");
        assert_eq!(format_quantity(3.0, Unit::Piece), "3");
    }
}
