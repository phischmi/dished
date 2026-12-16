//! Pure planning logic: weeks, the shopping list from planned recipes, and
//! recommendations. No database here, so it is easy to test.

use std::collections::HashSet;

use chrono::{Datelike, Duration, NaiveDate};

use crate::{
    db::recipes::Ingredient,
    units::{Amount, Category, Family, Unit, name_key, scale},
};

// ---------------------------------------------------------------------------
// Weeks

/// The Monday of the week `d` is in.
pub fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

/// The seven days Monday–Sunday of the week starting at `monday`.
pub fn week_days(monday: NaiveDate) -> [NaiveDate; 7] {
    std::array::from_fn(|i| monday + Duration::days(i as i64))
}

/// Parse "YYYY-MM-DD" and move to that week's Monday.
pub fn parse_week(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .ok()
        .map(monday)
}

// ---------------------------------------------------------------------------
// Shopping list

/// A recipe in the plan, with the servings to cook.
#[derive(Debug, Clone)]
pub struct Planned {
    pub title: String,
    /// Servings the recipe is written for.
    pub base_servings: i64,
    /// Servings to cook: the entry's override, else the household default.
    pub servings: i64,
    pub ingredients: Vec<Ingredient>,
}

/// Servings to cook for a plan entry: its override, else the household
/// default, else what the recipe is written for.
pub fn servings_for(entry: Option<i64>, household: Option<i64>, recipe: i64) -> i64 {
    entry
        .filter(|s| *s > 0)
        .or(household.filter(|s| *s > 0))
        .unwrap_or(recipe)
}

/// One line of the generated shopping list.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Identity across regenerations: name and unit family.
    pub key: String,
    pub name: String,
    pub amount: Option<Amount>,
    pub category: Category,
    pub is_staple: bool,
    /// Titles of the recipes that need it, in plan order, without repeats.
    pub sources: Vec<String>,
}

/// Pieces and "no unit" count the same things ("2 Zwiebeln", "1 Stück
/// Zwiebel").
fn shop_unit(u: Unit) -> Unit {
    if u == Unit::Piece { Unit::None } else { u }
}

fn family_code(u: Unit) -> String {
    match u.family() {
        Family::Mass => "mass".into(),
        Family::Volume => "volume".into(),
        Family::Own(u) => u.code().into(),
    }
}

/// Add up the ingredients of the planned recipes, scaled to the servings
/// cooked. g/kg and ml/l add up; other units only with themselves, so
/// "200 g Mehl" and "2 EL Mehl" stay two lines. An ingredient without a
/// quantity joins a line of the same name, or becomes its own line.
pub fn shopping_lines(planned: &[Planned]) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut unquantified: Vec<(&Ingredient, &str)> = Vec::new();
    for p in planned {
        for ing in &p.ingredients {
            let Some(q) = scale(ing.quantity, p.base_servings, p.servings) else {
                unquantified.push((ing, &p.title));
                continue;
            };
            let unit = shop_unit(ing.unit);
            let key = format!("{}|{}", name_key(&ing.name), family_code(unit));
            let amount = Amount { quantity: q, unit };
            match lines.iter_mut().find(|l| l.key == key) {
                Some(l) => {
                    l.amount = l.amount.and_then(|a| a.combine(amount)).or(Some(amount));
                    l.is_staple &= ing.is_staple;
                    if !l.sources.iter().any(|s| s == &p.title) {
                        l.sources.push(p.title.clone());
                    }
                }
                None => lines.push(Line {
                    key,
                    name: ing.name.clone(),
                    amount: Some(amount.normalized()),
                    category: ing.category,
                    is_staple: ing.is_staple,
                    sources: vec![p.title.clone()],
                }),
            }
        }
    }
    for (ing, title) in unquantified {
        let nk = name_key(&ing.name);
        let target = lines
            .iter_mut()
            .find(|l| l.key.split('|').next() == Some(nk.as_str()));
        match target {
            Some(l) => {
                if !l.sources.iter().any(|s| s == title) {
                    l.sources.push(title.to_string());
                }
            }
            None => lines.push(Line {
                key: format!("{nk}|-"),
                name: ing.name.clone(),
                amount: None,
                category: ing.category,
                is_staple: ing.is_staple,
                sources: vec![title.to_string()],
            }),
        }
    }
    for l in &mut lines {
        l.amount = l.amount.map(Amount::normalized);
    }
    lines
}

// ---------------------------------------------------------------------------
// Recommendations

/// A recipe that could be planned.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub recipe_id: i64,
    pub title: String,
    pub tags: Vec<String>,
    pub last_cooked: Option<NaiveDate>,
    /// Display names of the people who wished it (open wishes).
    pub wished_by: Vec<String>,
}

/// Why a recipe is recommended (or ranked lower).
#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    Wished(Vec<String>),
    NeverCooked,
    NotCookedFor(i64),
    /// Cooked only `n` days ago.
    RecentlyCooked(i64),
    /// Shares no tag with what the week already has.
    Variety,
    /// Shares tags with what the week already has.
    SimilarToWeek(Vec<String>),
}

impl Reason {
    /// English text for the assistant.
    pub fn text(&self) -> String {
        match self {
            Reason::Wished(names) => format!("wished by {}", names.join(", ")),
            Reason::NeverCooked => "never cooked yet".into(),
            Reason::NotCookedFor(d) => format!("not cooked for {d} days"),
            Reason::RecentlyCooked(d) => format!("cooked only {d} days ago"),
            Reason::Variety => "different from the rest of the week".into(),
            Reason::SimilarToWeek(tags) => format!("week already has {}", tags.join(", ")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Recommendation {
    pub recipe_id: i64,
    pub title: String,
    pub score: f64,
    pub reasons: Vec<Reason>,
}

/// Rank candidates for a week: wishes first, then what has not been cooked
/// for a long time, with a bonus for variety. Recipes already in the week
/// are left out.
pub fn recommend(
    candidates: &[Candidate],
    today: NaiveDate,
    week_recipes: &[i64],
    week_tags: &[String],
) -> Vec<Recommendation> {
    let planned: HashSet<i64> = week_recipes.iter().copied().collect();
    let week_tags: HashSet<&str> = week_tags.iter().map(String::as_str).collect();
    let mut out: Vec<Recommendation> = candidates
        .iter()
        .filter(|c| !planned.contains(&c.recipe_id))
        .map(|c| {
            let mut score = 0.0;
            let mut reasons = Vec::new();
            if !c.wished_by.is_empty() {
                score += 50.0 * c.wished_by.len().min(2) as f64;
                reasons.push(Reason::Wished(c.wished_by.clone()));
            }
            match c.last_cooked {
                None => {
                    score += 25.0;
                    reasons.push(Reason::NeverCooked);
                }
                Some(d) => {
                    let days = (today - d).num_days().max(0);
                    if days < 14 {
                        score -= 30.0 - days as f64;
                        reasons.push(Reason::RecentlyCooked(days));
                    } else {
                        score += 40.0 * (days.min(120) as f64 / 120.0);
                        if days >= 28 {
                            reasons.push(Reason::NotCookedFor(days));
                        }
                    }
                }
            }
            if !week_tags.is_empty() {
                let shared: Vec<String> = c
                    .tags
                    .iter()
                    .filter(|t| week_tags.contains(t.as_str()))
                    .cloned()
                    .collect();
                if shared.is_empty() {
                    score += 5.0;
                    reasons.push(Reason::Variety);
                } else {
                    score -= 8.0 * shared.len() as f64;
                    reasons.push(Reason::SimilarToWeek(shared));
                }
            }
            Recommendation {
                recipe_id: c.recipe_id,
                title: c.title.clone(),
                score,
                reasons,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn ing(q: Option<f64>, unit: Unit, name: &str) -> Ingredient {
        Ingredient {
            quantity: q,
            unit,
            name: name.into(),
            note: String::new(),
            category: crate::units::guess_category(name),
            is_staple: name == "Salz",
        }
    }

    #[test]
    fn weeks_start_on_monday() {
        assert_eq!(monday(d("2026-12-16")), d("2026-12-14"));
        assert_eq!(monday(d("2026-12-14")), d("2026-12-14"));
        assert_eq!(monday(d("2026-12-20")), d("2026-12-14"));
        assert_eq!(week_days(d("2026-12-14"))[6], d("2026-12-20"));
        assert_eq!(parse_week("2026-12-17"), Some(d("2026-12-14")));
        assert_eq!(parse_week("17.12.2026"), None);
    }

    #[test]
    fn servings_fall_back_in_order() {
        assert_eq!(servings_for(Some(6), Some(2), 4), 6);
        assert_eq!(servings_for(None, Some(2), 4), 2);
        assert_eq!(servings_for(None, None, 4), 4);
        assert_eq!(servings_for(Some(0), None, 4), 4);
    }

    #[test]
    fn shopping_lines_add_up_and_scale() {
        let pasta = Planned {
            title: "Pasta".into(),
            base_servings: 2,
            servings: 4,
            ingredients: vec![
                ing(Some(250.0), Unit::G, "Spaghetti"),
                ing(Some(100.0), Unit::Ml, "Sahne"),
                ing(Some(1.0), Unit::None, "Zitrone"),
                ing(None, Unit::None, "Salz"),
                ing(Some(2.0), Unit::Tbsp, "Mehl"),
            ],
        };
        let bake = Planned {
            title: "Kuchen".into(),
            base_servings: 4,
            servings: 4,
            ingredients: vec![
                ing(Some(0.6), Unit::Kg, "Mehl"),
                ing(Some(500.0), Unit::G, "mehl"),
                ing(Some(0.3), Unit::L, "Sahne"),
                ing(Some(1.0), Unit::Piece, "Zitrone"),
                ing(None, Unit::None, "Zitrone"),
                ing(Some(1.0), Unit::Pinch, "Salz"),
            ],
        };
        let lines = shopping_lines(&[pasta, bake]);
        let find = |key: &str| lines.iter().find(|l| l.key == key).unwrap();

        // Scaled ×2 for the pasta.
        assert_eq!(
            find("spaghetti|mass").amount,
            Some(Amount {
                quantity: 500.0,
                unit: Unit::G
            })
        );
        // 200 ml + 300 ml.
        assert_eq!(
            find("sahne|volume").amount,
            Some(Amount {
                quantity: 500.0,
                unit: Unit::Ml
            })
        );
        // 0.6 kg + 500 g = 1.1 kg; spoons of flour stay apart.
        let flour = find("mehl|mass");
        assert_eq!(
            flour.amount,
            Some(Amount {
                quantity: 1.1,
                unit: Unit::Kg
            })
        );
        assert_eq!(flour.sources, ["Kuchen"]);
        assert_eq!(
            find("mehl|tbsp").amount,
            Some(Amount {
                quantity: 4.0,
                unit: Unit::Tbsp
            })
        );
        // Pieces count with plain numbers; the unquantified lemon joins in.
        let lemon = find("zitrone|none");
        assert_eq!(
            lemon.amount,
            Some(Amount {
                quantity: 3.0,
                unit: Unit::None
            })
        );
        assert_eq!(lemon.sources, ["Pasta", "Kuchen"]);
        // Salt: a pinch, and the pasta's salt joins it; it is a staple.
        let salt = find("salz|pinch");
        assert!(salt.is_staple);
        assert_eq!(salt.sources, ["Kuchen", "Pasta"]);
        assert_eq!(lines.len(), 6);
    }

    #[test]
    fn unquantified_ingredients_get_their_own_line() {
        let p = Planned {
            title: "Salat".into(),
            base_servings: 2,
            servings: 2,
            ingredients: vec![
                ing(None, Unit::None, "Rucola"),
                ing(None, Unit::None, "rucola"),
            ],
        };
        let lines = shopping_lines(&[p]);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].key, "rucola|-");
        assert_eq!(lines[0].amount, None);
    }

    fn cand(id: i64, title: &str, tags: &[&str], last: Option<&str>, wished: &[&str]) -> Candidate {
        Candidate {
            recipe_id: id,
            title: title.into(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            last_cooked: last.map(d),
            wished_by: wished.iter().map(|t| t.to_string()).collect(),
        }
    }

    #[test]
    fn recommendations_rank_wishes_age_and_variety() {
        let today = d("2026-12-16");
        let cands = [
            cand(1, "Pasta", &["pasta"], Some("2026-12-10"), &[]),
            cand(2, "Suppe", &["suppe"], Some("2026-08-01"), &[]),
            cand(3, "Curry", &["curry"], None, &[]),
            cand(4, "Lasagne", &["pasta"], Some("2026-09-01"), &["Anna"]),
            cand(5, "Risotto", &["reis"], Some("2026-11-20"), &[]),
            cand(6, "Planned", &[], None, &["Anna"]),
        ];
        let recs = recommend(&cands, today, &[6], &["pasta".into()]);
        let order: Vec<i64> = recs.iter().map(|r| r.recipe_id).collect();
        assert_eq!(order, [4, 2, 3, 5, 1]);
        assert!(
            recs[0]
                .reasons
                .contains(&Reason::Wished(vec!["Anna".into()]))
        );
        assert!(
            recs[0]
                .reasons
                .contains(&Reason::SimilarToWeek(vec!["pasta".into()]))
        );
        assert!(recs[1].reasons.contains(&Reason::NotCookedFor(137)));
        assert!(recs[1].reasons.contains(&Reason::Variety));
        assert!(recs[2].reasons.contains(&Reason::NeverCooked));
        assert!(recs[4].reasons.contains(&Reason::RecentlyCooked(6)));
        assert_eq!(recs[4].reasons[0].text(), "cooked only 6 days ago");
    }
}
