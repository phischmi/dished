//! What the assistant sends back for a batch of posts, and its validation.
//! A submission is all or nothing: any error rejects the whole call.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{
    db::{
        recipes::{Ingredient, RecipeInput, Status, clean_tags},
        settings::Household,
    },
    units::{Category, Unit, guess_category, is_staple},
};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PostResult {
    /// The post_id from get_pending_posts.
    pub post_id: i64,
    /// true if the caption contains a recipe (at least a list of
    /// ingredients); false for everything else.
    pub is_recipe: bool,
    /// The recipe, required when is_recipe is true, absent otherwise.
    #[serde(default)]
    pub recipe: Option<DraftRecipe>,
    /// For is_recipe = false: a few words why (e.g. "holiday photo").
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DraftRecipe {
    /// Short dish name in the post's language, without emojis or hashtags.
    pub title: String,
    /// Servings stated in the post; leave out if the post does not say.
    #[serde(default)]
    pub servings: Option<i64>,
    /// One or two sentences about the dish, from the caption. May be empty.
    #[serde(default)]
    pub description: Option<String>,
    /// A few lower-case tags (dish type, main ingredient, cuisine,
    /// "vegetarisch", "schnell" …). Reuse existing tags where they fit.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Ingredients in the order of the post.
    pub ingredients: Vec<DraftIngredient>,
    /// Preparation steps in order, one instruction each, without numbering.
    #[serde(default)]
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DraftIngredient {
    /// Amount as a number (0.5 for "½"; the lower end of a range). Leave out
    /// for "a pinch of", "to taste" and the like – never guess.
    #[serde(default)]
    pub quantity: Option<f64>,
    /// Unit code; "none" when the quantity counts whole things without a unit.
    #[serde(default)]
    pub unit: Option<Unit>,
    /// The ingredient itself, singular where natural ("Zwiebel"), without
    /// amount or preparation.
    pub name: String,
    /// Preparation or remark ("gewürfelt", "optional", "zum Bestreuen").
    #[serde(default)]
    pub note: Option<String>,
    /// Shop section; guessed from the name if left out.
    #[serde(default)]
    pub category: Option<Category>,
    /// Pantry item that stays off the shopping list (salt, pepper, oil …);
    /// decided from the household's pantry list if left out.
    #[serde(default)]
    pub is_staple: Option<bool>,
}

/// A validated result for one post.
#[derive(Debug, Clone)]
pub struct Checked {
    pub post_id: i64,
    pub recipe: Option<RecipeInput>,
    pub reason: String,
}

const MAX_TITLE: usize = 120;
const MAX_TEXT: usize = 4000;
const MAX_INGREDIENTS: usize = 80;
const MAX_STEPS: usize = 60;

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Check a submission against the batch. Returns every problem at once, so
/// the assistant can fix them in one go.
pub fn check(
    batch_posts: &[i64],
    results: &[PostResult],
    household: &Household,
) -> Result<Vec<Checked>, Vec<String>> {
    let mut errors = Vec::new();
    let in_batch: HashSet<i64> = batch_posts.iter().copied().collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for (i, r) in results.iter().enumerate() {
        let at = format!("results[{i}] (post_id {})", r.post_id);
        if !in_batch.contains(&r.post_id) {
            errors.push(format!("{at}: post_id is not part of this batch"));
            continue;
        }
        if !seen.insert(r.post_id) {
            errors.push(format!("{at}: post_id appears more than once"));
            continue;
        }
        let reason = clean(r.reason.as_deref().unwrap_or(""))
            .chars()
            .take(200)
            .collect();
        match (r.is_recipe, &r.recipe) {
            (false, None) => out.push(Checked {
                post_id: r.post_id,
                recipe: None,
                reason,
            }),
            (false, Some(_)) => errors.push(format!(
                "{at}: is_recipe is false but a recipe was given; send either is_recipe=true with the recipe or is_recipe=false without one"
            )),
            (true, None) => errors.push(format!("{at}: is_recipe is true but recipe is missing")),
            (true, Some(d)) => match check_recipe(&at, d, household) {
                Ok(input) => out.push(Checked {
                    post_id: r.post_id,
                    recipe: Some(input),
                    reason,
                }),
                Err(mut e) => errors.append(&mut e),
            },
        }
    }
    let mut missing: Vec<i64> = batch_posts
        .iter()
        .copied()
        .filter(|p| !seen.contains(p))
        .collect();
    missing.sort_unstable();
    if !missing.is_empty() {
        errors.push(format!(
            "results must cover every post of the batch; missing post_ids: {missing:?}"
        ));
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

fn check_recipe(at: &str, d: &DraftRecipe, h: &Household) -> Result<RecipeInput, Vec<String>> {
    let mut errors = Vec::new();
    let title = clean(&d.title);
    if title.is_empty() {
        errors.push(format!("{at}: recipe.title must not be empty"));
    } else if title.chars().count() > MAX_TITLE {
        errors.push(format!(
            "{at}: recipe.title is longer than {MAX_TITLE} characters"
        ));
    }
    if let Some(s) = d.servings
        && !(1..=50).contains(&s)
    {
        errors.push(format!(
            "{at}: recipe.servings must be between 1 and 50 (or left out)"
        ));
    }
    let description = d.description.as_deref().unwrap_or("").trim().to_string();
    if description.chars().count() > MAX_TEXT {
        errors.push(format!("{at}: recipe.description is too long"));
    }
    if d.ingredients.is_empty() {
        errors.push(format!(
            "{at}: recipe.ingredients must not be empty (a post without ingredients is not a recipe)"
        ));
    } else if d.ingredients.len() > MAX_INGREDIENTS {
        errors.push(format!("{at}: more than {MAX_INGREDIENTS} ingredients"));
    }
    let mut ingredients = Vec::new();
    for (j, ing) in d.ingredients.iter().enumerate() {
        let iat = format!("{at}: recipe.ingredients[{j}]");
        let name = clean(&ing.name);
        if name.is_empty() {
            errors.push(format!("{iat}.name must not be empty"));
            continue;
        }
        if name.chars().count() > 100 {
            errors.push(format!("{iat}.name is too long; put details into note"));
        }
        if let Some(q) = ing.quantity
            && !(q.is_finite() && q > 0.0 && q < 100_000.0)
        {
            errors.push(format!(
                "{iat}.quantity must be a positive number (or left out)"
            ));
        }
        let unit = ing.unit.unwrap_or(Unit::None);
        if ing.quantity.is_none() && !matches!(unit, Unit::None | Unit::Pinch | Unit::Handful) {
            errors.push(format!(
                "{iat}: unit \"{unit}\" needs a quantity; leave out both if the post gives no amount"
            ));
        }
        ingredients.push(Ingredient {
            quantity: ing.quantity,
            unit,
            category: ing.category.unwrap_or_else(|| guess_category(&name)),
            is_staple: ing
                .is_staple
                .unwrap_or_else(|| is_staple(&name, &h.staples)),
            note: clean(ing.note.as_deref().unwrap_or("")),
            name,
        });
    }
    let steps: Vec<String> = d
        .steps
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if steps.len() > MAX_STEPS {
        errors.push(format!("{at}: more than {MAX_STEPS} steps"));
    }
    if steps.iter().any(|s| s.chars().count() > MAX_TEXT) {
        errors.push(format!("{at}: a step is too long"));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(RecipeInput {
        title,
        description,
        servings: d.servings.unwrap_or(h.default_servings),
        tags: clean_tags(&d.tags),
        status: Some(Status::Draft),
        ingredients,
        steps,
    })
}

/// A title for a draft made by hand from a caption: the first line with real
/// words, without hashtags, mentions and emojis ("🍋 Die BESTE
/// Zitronenpasta!!! #pasta" → "Die BESTE Zitronenpasta"). `None` if no line
/// has at least three letters.
pub fn title_from_caption(caption: &str) -> Option<String> {
    const MAX: usize = 80;
    caption.lines().find_map(|line| {
        let words: Vec<String> = line
            .split_whitespace()
            .filter(|w| !w.starts_with('#') && !w.starts_with('@'))
            .map(|w| {
                w.chars()
                    .filter(|c| c.is_alphanumeric() || "-'’&,.:()/+!?".contains(*c))
                    .collect::<String>()
            })
            .filter(|w| !w.is_empty())
            .collect();
        let mut title = words.join(" ");
        title = title
            .trim_matches(|c: char| !c.is_alphanumeric() && c != ')')
            .to_string();
        if title.chars().filter(|c| c.is_alphabetic()).count() < 3 {
            return None;
        }
        if title.chars().count() > MAX {
            let cut: String = title.chars().take(MAX).collect();
            title = match cut.rfind(' ') {
                Some(i) if i > MAX / 2 => cut[..i].to_string(),
                _ => cut,
            };
            title = title
                .trim_end_matches([',', '.', ':', '-', ' '])
                .to_string();
        }
        Some(title)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn household() -> Household {
        Household {
            default_servings: 2,
            staples: vec!["salz".into(), "olivenöl".into()],
            ..Default::default()
        }
    }

    fn parse(json: &str) -> Vec<PostResult> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_good_submission_passes() {
        let results = parse(
            r##"[
              {"post_id": 1, "is_recipe": true, "recipe": {
                "title": "  Pasta   al limone ", "servings": 4, "tags": ["Pasta", "#schnell"],
                "ingredients": [
                  {"quantity": 400, "unit": "g", "name": "Spaghetti"},
                  {"name": "Salz"},
                  {"quantity": 2, "unit": "tbsp", "name": "Olivenöl", "category": "dry_goods"},
                  {"quantity": 1, "name": "Zitrone", "note": "Abrieb und Saft"}
                ],
                "steps": ["Nudeln kochen.", " ", "Mischen."]}},
              {"post_id": 2, "is_recipe": false, "reason": "Urlaubsfoto"}
            ]"##,
        );
        let checked = check(&[1, 2], &results, &household()).unwrap();
        let r = checked[0].recipe.as_ref().unwrap();
        assert_eq!(r.title, "Pasta al limone");
        assert_eq!(r.servings, 4);
        assert_eq!(r.tags, ["pasta", "schnell"]);
        assert_eq!(r.status, Some(Status::Draft));
        assert_eq!(r.steps, ["Nudeln kochen.", "Mischen."]);
        assert_eq!(r.ingredients[0].category, Category::DryGoods);
        assert!(r.ingredients[1].is_staple && r.ingredients[2].is_staple);
        assert_eq!(r.ingredients[1].unit, Unit::None);
        assert_eq!(r.ingredients[3].category, Category::Produce);
        assert!(checked[1].recipe.is_none());
        assert_eq!(checked[1].reason, "Urlaubsfoto");
    }

    #[test]
    fn servings_default_to_the_household() {
        let results = parse(
            r#"[{"post_id": 5, "is_recipe": true, "recipe": {"title": "Suppe",
                 "ingredients": [{"quantity": 1, "unit": "l", "name": "Brühe"}]}}]"#,
        );
        let checked = check(&[5], &results, &household()).unwrap();
        assert_eq!(checked[0].recipe.as_ref().unwrap().servings, 2);
    }

    #[test]
    fn every_problem_is_reported() {
        let results = parse(
            r#"[
              {"post_id": 1, "is_recipe": true, "recipe": {"title": " ", "servings": 0,
                "ingredients": [{"quantity": -1, "unit": "g", "name": "Mehl"},
                                {"unit": "kg", "name": "Kartoffeln"},
                                {"quantity": 1, "name": ""}]}},
              {"post_id": 1, "is_recipe": false},
              {"post_id": 9, "is_recipe": false},
              {"post_id": 3, "is_recipe": true},
              {"post_id": 4, "is_recipe": false, "recipe": {"title": "X", "ingredients": []}},
              {"post_id": 6, "is_recipe": true, "recipe": {"title": "Leer", "ingredients": []}}
            ]"#,
        );
        let errors = check(&[1, 2, 3, 4, 6], &results, &household()).unwrap_err();
        let all = errors.join("\n");
        for needle in [
            "title must not be empty",
            "servings must be between 1 and 50",
            "ingredients[0].quantity must be a positive number",
            "unit \"kg\" needs a quantity",
            "ingredients[2].name must not be empty",
            "post_id appears more than once",
            "post_id 9): post_id is not part of this batch",
            "recipe is missing",
            "is_recipe is false but a recipe was given",
            "ingredients must not be empty",
            "missing post_ids: [2]",
        ] {
            assert!(all.contains(needle), "missing {needle:?} in\n{all}");
        }
    }

    #[test]
    fn unknown_units_and_fields_are_rejected_by_the_schema() {
        assert!(
            serde_json::from_str::<Vec<PostResult>>(
                r#"[{"post_id": 1, "is_recipe": true, "recipe": {"title": "X",
                     "ingredients": [{"quantity": 1, "unit": "EL", "name": "Öl"}]}}]"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<Vec<PostResult>>(
                r#"[{"post_id": 1, "is_recipe": false, "confidence": 0.3}]"#
            )
            .is_err()
        );
    }

    #[test]
    fn titles_from_captions() {
        let t = |c: &str| title_from_caption(c);
        assert_eq!(
            t("🍋 Die BESTE Zitronenpasta!!! #pasta #lecker").as_deref(),
            Some("Die BESTE Zitronenpasta")
        );
        assert_eq!(
            t("✨✨\n@freundin hat gekocht:\nKürbissuppe mit Ingwer 🎃").as_deref(),
            Some("hat gekocht"),
            "the first line with words counts"
        );
        assert_eq!(t("#food #yum\n🙂\n").as_deref(), None);
        assert_eq!(t("").as_deref(), None);
        let long = "Ofengemüse ".repeat(12);
        let got = t(&long).unwrap();
        assert!(
            got.chars().count() <= 80 && got.ends_with("Ofengemüse"),
            "{got}"
        );
    }
}
