//! View helpers for templates: time zone, dates, ingredient lines.

use std::sync::OnceLock;

use chrono::{NaiveDate, TimeZone};

use super::i18n::Tr;
use crate::{
    db::recipes::Ingredient,
    units::{self, format_quantity},
};

static TZ: OnceLock<chrono_tz::Tz> = OnceLock::new();

pub fn set_timezone(tz: chrono_tz::Tz) {
    let _ = TZ.set(tz);
}

pub fn tz() -> chrono_tz::Tz {
    *TZ.get().unwrap_or(&chrono_tz::Europe::Berlin)
}

/// Today in the configured time zone.
pub fn today() -> NaiveDate {
    tz().from_utc_datetime(&chrono::Utc::now().naive_utc())
        .date_naive()
}

/// An ingredient ready for display, scaled to the wanted servings.
#[derive(Debug, Clone)]
pub struct IngredientLine {
    /// "200 g", "2 EL", "3", or empty.
    pub amount: String,
    pub name: String,
    pub note: String,
    pub staple: bool,
}

/// "200 g", "2 EL", "3", or empty without a quantity.
pub fn amount_text(t: &Tr, quantity: Option<f64>, unit: units::Unit) -> String {
    match quantity {
        Some(q) => {
            let u = (t.unit_short)(unit, q);
            let n = format_quantity(q, unit);
            if u.is_empty() { n } else { format!("{n} {u}") }
        }
        None => String::new(),
    }
}

pub fn ingredient_lines(
    t: &Tr,
    items: &[Ingredient],
    from_servings: i64,
    to_servings: i64,
) -> Vec<IngredientLine> {
    items
        .iter()
        .map(|i| {
            let amount = amount_text(
                t,
                units::scale(i.quantity, from_servings, to_servings),
                i.unit,
            );
            IngredientLine {
                amount,
                name: i.name.clone(),
                note: i.note.clone(),
                staple: i.is_staple,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::{Category, Unit};

    #[test]
    fn lines_scale_and_translate() {
        let items = vec![
            Ingredient {
                quantity: Some(2.0),
                unit: Unit::Tbsp,
                name: "Olivenöl".into(),
                note: String::new(),
                category: Category::Other,
                is_staple: true,
            },
            Ingredient {
                quantity: Some(3.0),
                unit: Unit::Piece,
                name: "Eier".into(),
                note: String::new(),
                category: Category::Dairy,
                is_staple: false,
            },
            Ingredient {
                quantity: None,
                unit: Unit::None,
                name: "Salz".into(),
                note: String::new(),
                category: Category::Spices,
                is_staple: true,
            },
        ];
        let de = crate::web::i18n::Lang::De.tr();
        let l = ingredient_lines(de, &items, 2, 4);
        assert_eq!(l[0].amount, "4 EL");
        assert_eq!(l[1].amount, "6");
        assert_eq!(l[2].amount, "");
        let l = ingredient_lines(de, &items, 4, 1);
        assert_eq!(l[0].amount, "½ EL");
    }
}
