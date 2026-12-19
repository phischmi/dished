//! Deutsche Texte.

use super::tr::*;
use chrono::Weekday;

use crate::{
    db::users::Role,
    planning::Reason,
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
    recipe_deleted: "Rezept in den Papierkorb gelegt.",
    recipe_delete: "Rezept löschen",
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

    nav_import: "Import",
    consent_failed: "Verbindung nicht möglich",
    consent_retry: "Starte die Verbindung im Client (z. B. claude.ai → Connector) erneut.",
    consent_title: "Zugriff erlauben?",
    consent_wants: "möchte auf dished zugreifen.",
    consent_scope: "Er kann dann Rezepte, importierte Instagram-Posts und den Plan lesen, Rezeptentwürfe anlegen und Wochenpläne vorschlagen; beides prüft ein Küchenchef. Benutzer und Einstellungen kann er nicht ändern.",
    consent_redirect: "Weiterleitung an",
    allow: "Erlauben",
    deny: "Ablehnen",
    consent_revoke_hint: "Verbundene Clients kannst du jederzeit trennen unter",
    oauth_client_id_missing: "client_id fehlt.",
    oauth_redirect_uri_missing: "redirect_uri fehlt.",
    oauth_client_metadata: "Client-Metadaten",
    oauth_unknown_client: "Unbekannter Client. Bitte den Connector neu hinzufügen.",
    oauth_redirect_uri_not_registered: "redirect_uri ist für diesen Client nicht registriert.",
    oauth_unnamed_client: "Unbenannter Client",
    oauth_request_expired: "Die Anfrage ist abgelaufen. Bitte die Verbindung neu starten.",
    mcp_section: "Claude-Verbindung (MCP)",
    mcp_url_intro: "Server-URL für claude.ai (Einstellungen → Connectors → Eigenen Connector hinzufügen):",
    mcp_auth_hint: "Authentifizierung per OAuth: Beim Verbinden öffnet sich die Freigabeseite von dished. Dort meldest du dich als Küchenchef an und erlaubst den Zugriff.",
    mcp_static_token_active: "Zusätzlich ist ein statisches Token (DISHED_MCP_TOKEN) aktiv.",
    connected_clients: "Verbundene Clients",
    no_clients: "Noch kein Client verbunden.",
    disconnect: "Trennen",
    disconnect_confirm: "Diesen Client trennen? Er muss danach neu verbunden werden.",
    client_revoked: "Client getrennt. Seine Tokens sind jetzt ungültig.",
    import_export: "Instagram-Export",
    import_intro: "Fordere deine Informationen bei Instagram im JSON-Format an (Kontenübersicht → Deine Informationen und Berechtigungen → Deine Informationen herunterladen) und lade die ZIP-Datei hier hoch. Jeder neue Post wird mit seinen Fotos gespeichert; schon importierte Posts werden übersprungen, ein neuerer Export kann also einfach noch einmal importiert werden.",
    import_upload: "ZIP-Datei",
    import_upload_button: "Hochladen und importieren",
    import_upload_missing: "Wähle zuerst eine ZIP-Datei.",
    import_upload_broken: "Der Upload wurde unterbrochen. Bitte versuch es noch einmal.",
    import_folder: "Import-Ordner",
    import_folder_empty: "Der Ordner ist leer.",
    import_start: "Importieren",
    import_started: "Import gestartet.",
    import_running: "Import läuft …",
    import_finished: "Letzter Import abgeschlossen.",
    import_already_running: "Es läuft schon ein Import.",
    import_failed_unreadable: "Der Export konnte nicht gelesen werden:",
    import_failed_no_posts: "Keine Posts gefunden. Wurde der Export im JSON-Format (nicht HTML) angefordert?",
    import_problems: "Probleme",
    import_posts_title: "Importierte Posts",
    import_count_total: "Alle Posts",
    import_count_pending: "Warten auf Claude",
    import_count_drafted: "Entwürfe zu prüfen",
    import_count_approved: "Übernommen",
    import_count_merged: "Zusammengeführt",
    import_count_not_recipe: "Kein Rezept",
    import_count_skipped: "Verworfen",
    import_assistant: "Mit Claude auslesen",
    import_assistant_steps: "dished hat keine eigene KI. Verbinde Claude mit dished (siehe Claude-Verbindung) und bitte es, die wartenden Posts auszulesen, z. B. „Lies die neuen Instagram-Posts in dished ein“. Claude macht aus den Texten Rezeptentwürfe, die dann hier auf deine Prüfung warten.",
    review_title: "Entwürfe prüfen",
    review_intro: "Entwürfe, die Claude aus deinen Posts gemacht hat. Übernimm sie, bearbeite sie vorher, verwirf sie oder führe einen Entwurf mit einem ähnlichen Rezept zusammen (seine Fotos kommen dorthin).",
    review_empty: "Keine Entwürfe zu prüfen.",
    review_more: "Weitere anzeigen",
    review_approved: "Rezept übernommen.",
    review_skipped: "Entwurf verworfen.",
    review_merged: "Entwurf zusammengeführt, seine Fotos wurden ergänzt.",
    approve: "Übernehmen",
    skip: "Verwerfen",
    skip_confirm: "Diesen Entwurf mit seinen Fotos verwerfen?",
    merge_into: "Zusammenführen",
    possible_duplicates: "Ähnliche Rezepte",
    caption: "Instagram-Text",
    skipped_title: "Übersprungene Posts",
    skipped_intro: "Posts, die der Assistent nicht für ein Rezept hielt, und Entwürfe, die du verworfen hast. Wandle einen in einen Entwurf um und trag Zutaten und Schritte selbst ein, oder lösche ihn endgültig – ein erneuter Import desselben Exports holt ihn nicht zurück.",
    skipped_empty: "Keine übersprungenen Posts.",
    skipped_more: "Die neuesten werden angezeigt. Bearbeite diese, um weitere zu sehen.",
    skipped_no_photos: "Keine Fotos. Hatte der Post welche, holt ein erneuter Import des Exports sie zurück.",
    to_draft: "In Entwurf umwandeln",
    delete_for_good: "Endgültig löschen",
    delete_for_good_confirm: "Diesen Post samt Fotos endgültig löschen?",
    post_deleted: "Post gelöscht.",
    draft_from_post: "Entwurf aus dem Post angelegt. Trag Zutaten und Schritte ein – du kannst sie aus der Beschreibung als Text einfügen.",
    publish: "Veröffentlichen",
    save_draft: "Als Entwurf speichern",
    select: "Auswählen",
    select_all: "Alle auswählen",
    select_end: "Fertig",
    select_hint: "Tippe die Rezepte an, die du bearbeiten willst.",
    selected: "ausgewählt",
    bulk_edit: "Nacheinander bearbeiten",
    trash_days: "Papierkorb",
    trash_days_hint: "So viele Tage bleiben gelöschte Rezepte im Papierkorb, danach werden sie samt Fotos endgültig gelöscht (1–365).",
    trash_title: "Papierkorb",
    trash_none: "Der Papierkorb ist leer.",
    trash_empty: "Papierkorb leeren",
    trash_empty_confirm: "Alle Rezepte im Papierkorb samt Fotos endgültig löschen?",
    restore: "Wiederherstellen",
    purge_confirm: "Dieses Rezept samt Fotos endgültig löschen?",
    recipe_purged: "Rezept endgültig gelöscht.",
    nothing_selected: "Nichts ausgewählt.",
    queue_skip: "Überspringen",
    queue_stop: "Beenden",

    nav_plan: "Plan",
    format_day_month: "%d.%m.",
    plan_add: "Gericht hinzufügen",
    plan_draft: "Entwürfe lassen sich nicht planen. Veröffentliche das Rezept zuerst.",
    plan_removed: "Aus dem Plan entfernt.",
    plan_empty_day: "Nichts geplant",
    plan_this_week: "Diese Woche",
    plan_prev_week: "Vorige Woche",
    plan_next_week: "Nächste Woche",
    plan_remove_confirm: "Dieses Gericht aus dem Plan entfernen?",
    plan_box: "Plan",
    plan_on_day: "Tag",
    never_cooked: "Noch nie gekocht",
    add_to_plan: "In den Plan",
    recommendations: "Vorschläge",
    recommendations_empty: "Noch keine Vorschläge. Veröffentliche zuerst ein paar Rezepte.",
    plan_search: "Oder ein Rezept suchen",
    plan_pick: "Einplanen",
    wishes_title: "Wünsche",
    wishes_empty: "Keine offenen Wünsche. Öffne ein Rezept und tippe auf „Wünsch ich mir“.",
    wish_this: "Wünsch ich mir",
    wish_withdraw: "Wunsch zurückziehen",
    wish_added: "Wunsch notiert.",
    wish_withdrawn: "Wunsch zurückgezogen.",
    proposal_title: "Planvorschlag",
    proposal_review: "Ansehen",
    proposal_accept: "Übernehmen",
    proposal_reject: "Verwerfen",
    proposal_closed: "Über diesen Vorschlag wurde schon entschieden.",
    proposal_rejected: "Vorschlag verworfen.",
    proposal_done: "Über diesen Vorschlag wurde schon entschieden. Frag den Assistenten bei Bedarf nach einem neuen.",
    proposal_skip_hint: "Tage, an denen schon etwas geplant ist, werden beim Übernehmen übersprungen.",

    nav_shopping: "Einkauf",
    shopping_empty: "Die Liste ist leer. Erstelle sie aus dem Plan oder trag Sachen von Hand ein.",
    shopping_generate: "Liste aus dem Plan erstellen",
    shopping_generate_hint: "Von Hand eingetragene und abgehakte Sachen bleiben erhalten.",
    shopping_this_week: "Diese Woche",
    shopping_next_week: "Nächste Woche",
    shopping_from_today: "erst ab heute",
    shopping_add_placeholder: "z. B. 2 l Milch",
    shopping_add_empty: "Gib zuerst etwas ein.",
    shopping_pantry: "Vorrat prüfen",
    shopping_pantry_hint: "Meist zu Hause. Hak ab, was du kaufen musst.",
    shopping_clear: "Abgehakte entfernen",
    shopping_clear_confirm: "Alle abgehakten, von Hand eingetragenen Sachen entfernen?",
    shopping_cleared: "Abgehakte Sachen entfernt.",
    shopping_nothing_planned: "Für diese Tage ist nichts geplant.",
    shopping_manual: "von Hand",
    shopping_live: "Aktualisiert sich live",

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
    oauth_redirect_not_allowed: |uri| {
        format!("Die Weiterleitungsadresse {uri} ist nicht erlaubt (DISHED_OAUTH_REDIRECT_URIS).")
    },
    granted_by: |name| format!("erlaubt von {name}"),
    import_upload_hint: |mb| {
        format!("Bis {mb} MB. Sehr große Exporte kannst du stattdessen in den Import-Ordner legen.")
    },
    import_upload_too_large: |mb| {
        format!("Die Datei ist größer als {mb} MB. Leg sie stattdessen in den Import-Ordner.")
    },
    import_folder_hint: |path| {
        format!(
            "ZIP-Dateien und entpackte Exporte in {path} auf dem Server (in Docker: der Ordner import im Daten-Volume)."
        )
    },
    import_progress: |seen, new, known| {
        let posts = if seen == 1 {
            "1 Post gelesen".to_string()
        } else {
            format!("{seen} Posts gelesen")
        };
        format!("{posts}: {new} neu, {known} schon importiert.")
    },
    import_media: |photos, videos, failed| {
        let p = if photos == 1 {
            "1 Foto".to_string()
        } else {
            format!("{photos} Fotos")
        };
        let v = if videos == 1 {
            "1 Video".to_string()
        } else {
            format!("{videos} Videos")
        };
        format!("{p} importiert, {v} übersprungen, {failed} nicht lesbar.")
    },
    review_open: |n| {
        if n == 1 {
            "1 Entwurf prüfen".into()
        } else {
            format!("{n} Entwürfe prüfen")
        }
    },
    review_counts: |ingredients, steps, photos| {
        let i = if ingredients == 1 {
            "1 Zutat".to_string()
        } else {
            format!("{ingredients} Zutaten")
        };
        let s = if steps == 1 {
            "1 Schritt".to_string()
        } else {
            format!("{steps} Schritte")
        };
        let p = if photos == 1 {
            "1 Foto".to_string()
        } else {
            format!("{photos} Fotos")
        };
        format!("{i} · {s} · {p}")
    },
    weekday_short: |d| match d {
        Weekday::Mon => "Mo",
        Weekday::Tue => "Di",
        Weekday::Wed => "Mi",
        Weekday::Thu => "Do",
        Weekday::Fri => "Fr",
        Weekday::Sat => "Sa",
        Weekday::Sun => "So",
    },
    weekday_long: |d| match d {
        Weekday::Mon => "Montag",
        Weekday::Tue => "Dienstag",
        Weekday::Wed => "Mittwoch",
        Weekday::Thu => "Donnerstag",
        Weekday::Fri => "Freitag",
        Weekday::Sat => "Samstag",
        Weekday::Sun => "Sonntag",
    },
    week_label: |week, from, to| format!("KW {week} · {from} – {to}"),
    plan_added: |title, day| format!("{title} für {day} eingeplant."),
    last_cooked: |day| format!("Zuletzt gekocht: {day}"),
    planned_on: |days| format!("Geplant: {days}"),
    wished_by: |names| format!("Gewünscht von {names}"),
    proposal_open: |n| {
        if n == 1 {
            "Der Assistent schlägt 1 Gericht für diese Woche vor.".into()
        } else {
            format!("Der Assistent schlägt {n} Gerichte für diese Woche vor.")
        }
    },
    proposal_accepted: |added, skipped| {
        let a = if added == 1 {
            "1 Gericht übernommen".to_string()
        } else {
            format!("{added} Gerichte übernommen")
        };
        if skipped == 0 {
            format!("{a}.")
        } else {
            format!("{a}, {skipped} übersprungen (Tag schon verplant).")
        }
    },
    proposal_taken: |titles| format!("Schon geplant: {titles} – wird übersprungen"),
    reason: |r| match r {
        Reason::Wished(names) => format!("gewünscht von {}", names.join(", ")),
        Reason::NeverCooked => "noch nie gekocht".into(),
        Reason::NotCookedFor(d) if *d >= 14 => format!("seit {} Wochen nicht gekocht", d / 7),
        Reason::NotCookedFor(d) => format!("seit {d} Tagen nicht gekocht"),
        Reason::RecentlyCooked(d) => format!("vor {d} Tagen gekocht"),
        Reason::Variety => "bringt Abwechslung".into(),
        Reason::SimilarToWeek(tags) => format!("Woche hat schon {}", tags.join(", ")),
    },
    shopping_added: |n| {
        if n == 1 {
            "1 Sache hinzugefügt.".into()
        } else {
            format!("{n} Sachen hinzugefügt.")
        }
    },
    shopping_generated: |n| {
        if n == 1 {
            "Liste aus 1 geplanten Gericht erstellt.".into()
        } else {
            format!("Liste aus {n} geplanten Gerichten erstellt.")
        }
    },
    shopping_range: |from, to| format!("Aus dem Plan für {from} – {to}"),
    shopping_for: |titles| format!("für {titles}"),
    photo_count: |n| {
        if n == 1 {
            "1 Foto".into()
        } else {
            format!("{n} Fotos")
        }
    },
    skipped_reason: |r| format!("Assistent: {r}"),
    untitled_post: |date| {
        if date.is_empty() {
            "Instagram-Post".into()
        } else {
            format!("Instagram-Post vom {date}")
        }
    },
    import_restored: |n| {
        if n == 1 {
            "Fotos für 1 übersprungenen Post wiederhergestellt.".into()
        } else {
            format!("Fotos für {n} übersprungene Posts wiederhergestellt.")
        }
    },
    drafts_work: |n| format!("Entwürfe abarbeiten ({n})"),
    queue_progress: |pos, of| format!("Rezept {pos} von {of}"),
    queue_done: |n| {
        if n == 1 {
            "Fertig: Das Rezept ist durch.".into()
        } else {
            format!("Fertig: Alle {n} Rezepte sind durch.")
        }
    },
    recipe_published: |title| format!("„{title}“ veröffentlicht."),
    recipe_saved_draft: |title| format!("„{title}“ als Entwurf gespeichert."),
    recipe_saved_named: |title| format!("„{title}“ gespeichert."),
    recipes_published: |n| {
        if n == 1 {
            "1 Rezept veröffentlicht.".into()
        } else {
            format!("{n} Rezepte veröffentlicht.")
        }
    },
    recipes_trashed: |n| {
        if n == 1 {
            "1 Rezept in den Papierkorb gelegt.".into()
        } else {
            format!("{n} Rezepte in den Papierkorb gelegt.")
        }
    },
    trash_link: |n| format!("Papierkorb ({n})"),
    trash_intro: |days| {
        format!("Gelöschte Rezepte bleiben {days} Tage hier, danach werden sie endgültig gelöscht.")
    },
    trashed_on: |deleted, gone| format!("Gelöscht am {deleted} · endgültig weg ab {gone}"),
    recipe_restored: |title| format!("„{title}“ wiederhergestellt."),
    trash_emptied: |n| {
        if n == 1 {
            "1 Rezept endgültig gelöscht.".into()
        } else {
            format!("{n} Rezepte endgültig gelöscht.")
        }
    },
};
