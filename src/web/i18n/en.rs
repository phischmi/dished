//! English texts (also the fallback language).

use super::tr::*;
use crate::{
    db::users::Role,
    units::{Category, Unit},
};

pub static TR: Tr = Tr {
    nav_recipes: "Recipes",
    nav_users: "Users",
    nav_settings: "Settings",
    nav_account: "Account",
    switch_lang: "Auf Deutsch umschalten",
    toggle_theme: "Theme",
    theme_system: "System",
    theme_light: "Light",
    theme_dark: "Dark",
    source_code: "Source code",
    footer_credit: "coded with ❤️ and 🤖",
    save: "Save",
    cancel: "Cancel",
    edit: "Edit",
    delete: "Delete",
    add: "Add",
    back: "Back",
    search: "Search",
    appearance: "Appearance",
    language: "Language",

    login_title: "Sign in",
    login_button: "Sign in",
    setup_title: "Set up dished",
    setup_intro: "Create the first account. It is a head chef and can add everyone else. As a safeguard you need the setup code that dished writes to its log on startup.",
    setup_code: "Setup code",
    setup_code_hint: "Find it with: docker compose logs dished | grep setup",
    setup_button: "Create account",
    username: "User name",
    username_hint: "For signing in: letters, digits, . - _",
    display_name: "Name",
    display_name_hint: "Shown next to wishes, e.g. your first name.",
    password: "Password",
    new_login_password: "New password",
    repeat_password: "Repeat password",
    current_password: "Current password",
    change_password: "Change password",
    login_section: "Sign-in",
    active_sessions: "Signed-in devices",
    logout: "Sign out",
    logout_others: "Sign out all other devices",
    forgot_password_hint: "Forgot your password? A head chef can set a new one under Users.",
    login_passwords_differ: "The two passwords do not match.",
    login_password_too_long: "The password is too long.",
    login_wrong_password: "Wrong user name or password.",
    login_deactivated: "This account is deactivated.",
    login_setup_code_wrong: "The setup code is wrong. You find it in the container log.",
    login_current_password_wrong: "The current password is wrong.",
    login_password_changed: "Password changed. Other devices were signed out.",
    username_invalid: "User names have 1 to 40 letters, digits, dots, dashes or underscores.",
    username_taken: "This user name is taken.",

    users_intro: "Head chefs may do everything. Guests browse recipes, see the plan, wish dishes and use the shopping list.",
    user_new: "New user",
    role: "Role",
    initial_password: "Password",
    user_created: "User created.",
    user_saved: "User saved.",
    user_inactive: "deactivated",
    user_you: "you",
    deactivate: "Deactivate",
    activate: "Activate",
    reset_password: "Set password",
    reset_password_hint: "Sets a new password and signs the user out everywhere.",
    last_chef: "There must always be at least one active head chef.",
    not_yourself: "You cannot do that to your own account.",

    household: "Household",
    default_servings: "Default servings",
    default_servings_hint: "How many people you usually cook for. The plan and the shopping list scale recipes to this.",
    staples: "Pantry staples",
    staples_hint: "Comma-separated. Ingredients with these names are marked as staples and left off the shopping list by default.",
    settings_saved: "Settings saved.",
    signed_in_as: "Signed in as",
    name_saved: "Name saved.",

    recipe_new: "New recipe",
    recipe_edit: "Edit recipe",
    search_recipes: "Search title or tag",
    no_recipes: "No recipes yet.",
    no_recipes_found: "No recipe matches.",
    all_tags: "All",
    show_drafts: "Show drafts",
    draft: "Draft",
    published: "Published",
    status: "Status",
    title_label: "Title",
    description: "Description",
    servings: "Servings",
    tags: "Tags",
    tags_hint: "Comma-separated, e.g. pasta, vegetarian, quick",
    ingredients: "Ingredients",
    ingredients_hint: "Staples (salt, oil …) stay off the shopping list.",
    ingredients_paste: "Add ingredients as text",
    ingredients_paste_hint: "One per line, e.g. “200 g flour, sifted” or “2 tbsp olive oil”. Quantity, unit and name are recognised.",
    ingredient_add: "Add row",
    quantity: "Qty",
    unit: "Unit",
    name: "Name",
    note: "Note",
    category: "Section",
    staple: "Staple",
    staple_hint: "Not on the shopping list",
    steps: "Steps",
    steps_hint: "One step per line.",
    photos: "Photos",
    photos_add: "Add photos",
    photos_hint: "The first photo is the cover.",
    photo_cover: "Cover",
    make_cover: "Make cover",
    photo_delete_confirm: "Delete this photo?",
    photo_saved: "Photo saved.",
    photo_deleted: "Photo deleted.",
    photo_invalid: "Only JPEG, PNG and WebP photos are accepted.",
    no_photos: "No photos yet.",
    recipe_saved: "Recipe saved.",
    recipe_deleted: "Recipe deleted.",
    recipe_delete: "Delete recipe",
    recipe_delete_confirm: "Delete this recipe with all its photos?",
    recipe_title_required: "The recipe needs a title.",
    from_instagram: "From Instagram",
    on_instagram: "View on Instagram",
    no_ingredients: "No ingredients.",
    no_steps: "No steps.",
    less: "Fewer",
    more: "More",
    format_date: "%Y-%m-%d",
    format_datetime: "%Y-%m-%d %H:%M",
    ago_future: "in the future",
    ago_now: "just now",
    ago_never: "never",

    role_name: |r| match r {
        Role::Chef => "Head chef",
        Role::Guest => "Guest",
    },
    category_name: |c| match c {
        Category::Produce => "Fruit & vegetables",
        Category::Dairy => "Dairy & eggs",
        Category::MeatFish => "Meat & fish",
        Category::DryGoods => "Dry goods",
        Category::Spices => "Spices",
        Category::Frozen => "Frozen",
        Category::Other => "Other",
    },
    unit_short: |u, q| match u {
        Unit::G => "g",
        Unit::Kg => "kg",
        Unit::Ml => "ml",
        Unit::L => "l",
        Unit::Tsp => "tsp",
        Unit::Tbsp => "tbsp",
        Unit::Cup if q > 1.0 => "cups",
        Unit::Cup => "cup",
        Unit::Piece | Unit::None => "",
        Unit::Pinch if q > 1.0 => "pinches",
        Unit::Pinch => "pinch",
        Unit::Can if q > 1.0 => "cans",
        Unit::Can => "can",
        Unit::Jar if q > 1.0 => "jars",
        Unit::Jar => "jar",
        Unit::Pack if q > 1.0 => "packs",
        Unit::Pack => "pack",
        Unit::Bunch if q > 1.0 => "bunches",
        Unit::Bunch => "bunch",
        Unit::Clove if q > 1.0 => "cloves",
        Unit::Clove => "clove",
        Unit::Slice if q > 1.0 => "slices",
        Unit::Slice => "slice",
        Unit::Sprig if q > 1.0 => "sprigs",
        Unit::Sprig => "sprig",
        Unit::Handful if q > 1.0 => "handfuls",
        Unit::Handful => "handful",
    },
    unit_name: |u| match u {
        Unit::G => "g",
        Unit::Kg => "kg",
        Unit::Ml => "ml",
        Unit::L => "l",
        Unit::Tsp => "tsp",
        Unit::Tbsp => "tbsp",
        Unit::Cup => "cup",
        Unit::Piece => "piece",
        Unit::Pinch => "pinch",
        Unit::Can => "can",
        Unit::Jar => "jar",
        Unit::Pack => "pack",
        Unit::Bunch => "bunch",
        Unit::Clove => "clove",
        Unit::Slice => "slice",
        Unit::Sprig => "sprig",
        Unit::Handful => "handful",
        Unit::None => "–",
    },

    login_password_too_short: |min| format!("The password needs at least {min} characters."),
    login_locked: |count| {
        if count == 1 {
            "Too many failed attempts. Please try again in a minute.".into()
        } else {
            format!("Too many failed attempts. Please try again in {count} minutes.")
        }
    },
    login_signed_out_others: |count| {
        if count == 1 {
            "Signed out 1 other session.".into()
        } else {
            format!("Signed out {count} other sessions.")
        }
    },
    password_was_reset: |user, pw| {
        format!("New password for {user}: {pw} – pass it on; it is shown only once.")
    },
    servings_count: |count| {
        if count == 1 {
            "1 serving".into()
        } else {
            format!("{count} servings")
        }
    },
    recipe_count: |count| {
        if count == 1 {
            "1 recipe".into()
        } else {
            format!("{count} recipes")
        }
    },
    photos_saved: |count| {
        if count == 1 {
            "1 photo saved.".into()
        } else {
            format!("{count} photos saved.")
        }
    },
    posted_on: |date| format!("Posted on {date}"),
    ago_minutes: |count| {
        if count == 1 {
            "1 min ago".into()
        } else {
            format!("{count} min ago")
        }
    },
    ago_hours: |count| {
        if count == 1 {
            "1 h ago".into()
        } else {
            format!("{count} h ago")
        }
    },
    ago_days: |count| {
        if count == 1 {
            "1 day ago".into()
        } else {
            format!("{count} days ago")
        }
    },
};
