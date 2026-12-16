//! Deutsche Texte.

use super::tr::*;
use crate::{
    db::users::Role,
    units::{Category, Unit},
};

pub static TR: Tr = Tr {
    nav_recipes: "Rezepte",
    nav_users: "Benutzer",
    nav_settings: "Einstellungen",
    nav_account: "Konto",
    switch_lang: "Switch to English",
    toggle_theme: "Darstellung",
    theme_system: "System",
    theme_light: "Hell",
    theme_dark: "Dunkel",
    source_code: "Quellcode",
    footer_credit: "mit ❤️ und 🤖 programmiert",
    save: "Speichern",
    cancel: "Abbrechen",
    edit: "Bearbeiten",
    delete: "Löschen",
    add: "Hinzufügen",
    back: "Zurück",
    search: "Suchen",
    appearance: "Darstellung",
    language: "Sprache",

    login_title: "Anmelden",
    login_button: "Anmelden",
    setup_title: "dished einrichten",
    setup_intro: "Lege das erste Konto an. Es ist ein Küchenchef und kann alle weiteren anlegen. Zur Sicherheit brauchst du dafür den Einrichtungscode, den dished beim Start ins Log schreibt.",
    setup_code: "Einrichtungscode",
    setup_code_hint: "Zu finden mit: docker compose logs dished | grep setup",
    setup_button: "Konto anlegen",
    username: "Benutzername",
    username_hint: "Zum Anmelden: Buchstaben, Ziffern, . - _",
    display_name: "Name",
    display_name_hint: "Steht bei Wünschen, z. B. dein Vorname.",
    password: "Passwort",
    new_login_password: "Neues Passwort",
    repeat_password: "Passwort wiederholen",
    current_password: "Aktuelles Passwort",
    change_password: "Passwort ändern",
    login_section: "Anmeldung",
    active_sessions: "Angemeldete Geräte",
    logout: "Abmelden",
    logout_others: "Alle anderen Geräte abmelden",
    forgot_password_hint: "Passwort vergessen? Ein Küchenchef kann unter „Benutzer“ ein neues setzen.",
    login_passwords_differ: "Die beiden Passwörter stimmen nicht überein.",
    login_password_too_long: "Das Passwort ist zu lang.",
    login_wrong_password: "Benutzername oder Passwort falsch.",
    login_deactivated: "Dieses Konto ist deaktiviert.",
    login_setup_code_wrong: "Der Einrichtungscode stimmt nicht. Du findest ihn im Log des Containers.",
    login_current_password_wrong: "Das aktuelle Passwort stimmt nicht.",
    login_password_changed: "Passwort geändert. Andere Geräte wurden abgemeldet.",
    username_invalid: "Benutzernamen haben 1 bis 40 Buchstaben, Ziffern, Punkte, Binde- oder Unterstriche.",
    username_taken: "Dieser Benutzername ist schon vergeben.",

    users_intro: "Küchenchefs dürfen alles. Gäste sehen Rezepte und Plan, wünschen sich Gerichte und nutzen die Einkaufsliste.",
    user_new: "Neuer Benutzer",
    role: "Rolle",
    initial_password: "Passwort",
    user_created: "Benutzer angelegt.",
    user_saved: "Benutzer gespeichert.",
    user_inactive: "deaktiviert",
    user_you: "du",
    deactivate: "Deaktivieren",
    activate: "Aktivieren",
    reset_password: "Passwort setzen",
    reset_password_hint: "Setzt ein neues Passwort und meldet den Benutzer überall ab.",
    last_chef: "Es muss immer mindestens einen aktiven Küchenchef geben.",
    not_yourself: "Das geht nicht mit deinem eigenen Konto.",

    household: "Haushalt",
    default_servings: "Portionen",
    default_servings_hint: "Für wie viele Personen ihr normalerweise kocht. Plan und Einkaufsliste rechnen Rezepte darauf um.",
    staples: "Vorräte",
    staples_hint: "Durch Kommas getrennt. Zutaten mit diesen Namen gelten als Vorrat und stehen standardmäßig nicht auf der Einkaufsliste.",
    settings_saved: "Einstellungen gespeichert.",
    signed_in_as: "Angemeldet als",
    name_saved: "Name gespeichert.",

    recipe_new: "Neues Rezept",
    recipe_edit: "Rezept bearbeiten",
    search_recipes: "Titel oder Tag suchen",
    no_recipes: "Noch keine Rezepte.",
    no_recipes_found: "Kein Rezept gefunden.",
    all_tags: "Alle",
    show_drafts: "Entwürfe zeigen",
    draft: "Entwurf",
    published: "Veröffentlicht",
    status: "Status",
    title_label: "Titel",
    description: "Beschreibung",
    servings: "Portionen",
    tags: "Tags",
    tags_hint: "Durch Kommas getrennt, z. B. pasta, vegetarisch, schnell",
    ingredients: "Zutaten",
    ingredients_hint: "Vorräte (Salz, Öl …) kommen nicht auf die Einkaufsliste.",
    ingredients_paste: "Zutaten als Text hinzufügen",
    ingredients_paste_hint: "Eine pro Zeile, z. B. „200 g Mehl, gesiebt“ oder „2 EL Olivenöl“. Menge, Einheit und Name werden erkannt.",
    ingredient_add: "Zeile hinzufügen",
    quantity: "Menge",
    unit: "Einheit",
    name: "Name",
    note: "Hinweis",
    category: "Abteilung",
    staple: "Vorrat",
    staple_hint: "Nicht auf die Einkaufsliste",
    steps: "Zubereitung",
    steps_hint: "Ein Schritt pro Zeile.",
    photos: "Fotos",
    photos_add: "Fotos hinzufügen",
    photos_hint: "Das erste Foto ist das Titelbild.",
    photo_cover: "Titelbild",
    make_cover: "Als Titelbild",
    photo_delete_confirm: "Dieses Foto löschen?",
    photo_saved: "Foto gespeichert.",
    photo_deleted: "Foto gelöscht.",
    photo_invalid: "Nur Fotos im Format JPEG, PNG oder WebP.",
    no_photos: "Noch keine Fotos.",
    recipe_saved: "Rezept gespeichert.",
    recipe_deleted: "Rezept gelöscht.",
    recipe_delete: "Rezept löschen",
    recipe_delete_confirm: "Dieses Rezept mit allen Fotos löschen?",
    recipe_title_required: "Das Rezept braucht einen Titel.",
    from_instagram: "Von Instagram",
    on_instagram: "Auf Instagram ansehen",
    no_ingredients: "Keine Zutaten.",
    no_steps: "Keine Schritte.",
    less: "Weniger",
    more: "Mehr",
    format_date: "%d.%m.%Y",
    format_datetime: "%d.%m.%Y, %H:%M",
    ago_future: "in der Zukunft",
    ago_now: "gerade eben",
    ago_never: "nie",

    role_name: |r| match r {
        Role::Chef => "Küchenchef",
        Role::Guest => "Gast",
    },
    category_name: |c| match c {
        Category::Produce => "Obst & Gemüse",
        Category::Dairy => "Milchprodukte & Eier",
        Category::MeatFish => "Fleisch & Fisch",
        Category::DryGoods => "Trockenware",
        Category::Spices => "Gewürze",
        Category::Frozen => "Tiefkühl",
        Category::Other => "Sonstiges",
    },
    unit_short: |u, q| match u {
        Unit::G => "g",
        Unit::Kg => "kg",
        Unit::Ml => "ml",
        Unit::L => "l",
        Unit::Tsp => "TL",
        Unit::Tbsp => "EL",
        Unit::Cup if q > 1.0 => "Tassen",
        Unit::Cup => "Tasse",
        Unit::Piece | Unit::None => "",
        Unit::Pinch if q > 1.0 => "Prisen",
        Unit::Pinch => "Prise",
        Unit::Can if q > 1.0 => "Dosen",
        Unit::Can => "Dose",
        Unit::Jar if q > 1.0 => "Gläser",
        Unit::Jar => "Glas",
        Unit::Pack => "Pck.",
        Unit::Bunch => "Bund",
        Unit::Clove if q > 1.0 => "Zehen",
        Unit::Clove => "Zehe",
        Unit::Slice if q > 1.0 => "Scheiben",
        Unit::Slice => "Scheibe",
        Unit::Sprig if q > 1.0 => "Zweige",
        Unit::Sprig => "Zweig",
        Unit::Handful => "Handvoll",
    },
    unit_name: |u| match u {
        Unit::G => "g",
        Unit::Kg => "kg",
        Unit::Ml => "ml",
        Unit::L => "l",
        Unit::Tsp => "TL",
        Unit::Tbsp => "EL",
        Unit::Cup => "Tasse",
        Unit::Piece => "Stück",
        Unit::Pinch => "Prise",
        Unit::Can => "Dose",
        Unit::Jar => "Glas",
        Unit::Pack => "Packung",
        Unit::Bunch => "Bund",
        Unit::Clove => "Zehe",
        Unit::Slice => "Scheibe",
        Unit::Sprig => "Zweig",
        Unit::Handful => "Handvoll",
        Unit::None => "–",
    },

    login_password_too_short: |min| format!("Das Passwort braucht mindestens {min} Zeichen."),
    login_locked: |count| {
        if count == 1 {
            "Zu viele Fehlversuche. Bitte in einer Minute erneut versuchen.".into()
        } else {
            format!("Zu viele Fehlversuche. Bitte in {count} Minuten erneut versuchen.")
        }
    },
    login_signed_out_others: |count| {
        if count == 1 {
            "1 andere Sitzung abgemeldet.".into()
        } else {
            format!("{count} andere Sitzungen abgemeldet.")
        }
    },
    password_was_reset: |user, pw| {
        format!("Neues Passwort für {user}: {pw} – gib es weiter; es wird nur einmal angezeigt.")
    },
    servings_count: |count| {
        if count == 1 {
            "1 Portion".into()
        } else {
            format!("{count} Portionen")
        }
    },
    recipe_count: |count| {
        if count == 1 {
            "1 Rezept".into()
        } else {
            format!("{count} Rezepte")
        }
    },
    photos_saved: |count| {
        if count == 1 {
            "1 Foto gespeichert.".into()
        } else {
            format!("{count} Fotos gespeichert.")
        }
    },
    posted_on: |date| format!("Gepostet am {date}"),
    ago_minutes: |count| {
        if count == 1 {
            "vor 1 Min.".into()
        } else {
            format!("vor {count} Min.")
        }
    },
    ago_hours: |count| {
        if count == 1 {
            "vor 1 Std.".into()
        } else {
            format!("vor {count} Std.")
        }
    },
    ago_days: |count| {
        if count == 1 {
            "vor 1 Tag".into()
        } else {
            format!("vor {count} Tagen")
        }
    },
};
