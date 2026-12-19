//! English texts (also the fallback language).

use super::tr::*;
use chrono::Weekday;

use crate::{
    db::users::Role,
    planning::Reason,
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
    recipe_deleted: "Recipe moved to the trash.",
    recipe_delete: "Delete recipe",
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

    nav_import: "Import",
    consent_failed: "Cannot connect",
    consent_retry: "Start the connection again in the client (e.g. claude.ai → connector).",
    consent_title: "Allow access?",
    consent_wants: "wants to access dished.",
    consent_scope: "It can then read recipes, imported Instagram posts and the plan, create recipe drafts and propose week plans; a chef reviews both. It cannot change users or settings.",
    consent_redirect: "Redirects to",
    allow: "Allow",
    deny: "Deny",
    consent_revoke_hint: "You can disconnect clients at any time under",
    oauth_client_id_missing: "client_id is missing.",
    oauth_redirect_uri_missing: "redirect_uri is missing.",
    oauth_client_metadata: "Client metadata",
    oauth_unknown_client: "Unknown client. Please add the connector again.",
    oauth_redirect_uri_not_registered: "redirect_uri is not registered for this client.",
    oauth_unnamed_client: "Unnamed client",
    oauth_request_expired: "The request has expired. Please start the connection again.",
    mcp_section: "Claude connection (MCP)",
    mcp_url_intro: "Server URL for claude.ai (Settings → Connectors → Add custom connector):",
    mcp_auth_hint: "Authentication via OAuth: when connecting, dished's consent page opens. Sign in there as a chef and allow the access.",
    mcp_static_token_active: "A static token (DISHED_MCP_TOKEN) is active as well.",
    connected_clients: "Connected clients",
    no_clients: "No client connected yet.",
    disconnect: "Disconnect",
    disconnect_confirm: "Disconnect this client? It has to be connected again afterwards.",
    client_revoked: "Client disconnected. Its tokens are invalid now.",
    import_export: "Instagram export",
    import_intro: "Request your information from Instagram in JSON format (Accounts Center → Your information and permissions → Download your information) and upload the ZIP file here. Every new post is stored with its photos; posts imported before are skipped, so a newer export can simply be imported again.",
    import_upload: "ZIP file",
    import_upload_button: "Upload and import",
    import_upload_missing: "Choose a ZIP file first.",
    import_upload_broken: "The upload was interrupted. Please try again.",
    import_folder: "Import folder",
    import_folder_empty: "The folder is empty.",
    import_start: "Import",
    import_started: "Import started.",
    import_running: "Import is running …",
    import_finished: "Last import finished.",
    import_already_running: "An import is already running.",
    import_failed_unreadable: "The export could not be read:",
    import_failed_no_posts: "No posts found. Was the export requested in JSON format (not HTML)?",
    import_problems: "Problems",
    import_posts_title: "Imported posts",
    import_count_total: "All posts",
    import_count_pending: "Waiting for Claude",
    import_count_drafted: "Drafts to review",
    import_count_approved: "Approved",
    import_count_merged: "Merged",
    import_count_not_recipe: "Not a recipe",
    import_count_skipped: "Discarded",
    import_assistant: "Read with Claude",
    import_assistant_steps: "dished has no AI of its own. Connect Claude to dished (see Claude connection) and ask it to read the waiting posts, e.g. “Read the new Instagram posts in dished”. Claude turns the captions into recipe drafts, which then wait here for review.",
    review_title: "Review drafts",
    review_intro: "Drafts Claude made from your posts. Approve them, edit them first, discard them, or merge a draft into a similar recipe (its photos are added there).",
    review_empty: "No drafts waiting for review.",
    review_more: "Show more",
    review_approved: "Recipe approved.",
    review_skipped: "Draft discarded.",
    review_merged: "Draft merged; its photos were added.",
    approve: "Approve",
    skip: "Discard",
    skip_confirm: "Discard this draft and its photos?",
    merge_into: "Merge into",
    possible_duplicates: "Similar recipes",
    caption: "Instagram text",
    skipped_title: "Skipped posts",
    skipped_intro: "Posts the assistant did not take for a recipe, and drafts you discarded. Turn one into a draft and add the ingredients and steps yourself, or delete it for good – importing the same export again will not bring it back.",
    skipped_empty: "No skipped posts.",
    skipped_more: "Showing the newest. Handle these to see more.",
    skipped_no_photos: "No photos. If the post had some, importing the export again brings them back.",
    to_draft: "Turn into draft",
    delete_for_good: "Delete for good",
    delete_for_good_confirm: "Delete this post with its photos for good?",
    post_deleted: "Post deleted.",
    draft_from_post: "Draft created from the post. Add the ingredients and steps – you can paste them from the description as text.",
    publish: "Publish",
    save_draft: "Save as draft",
    select: "Select",
    select_all: "Select all",
    select_end: "Done",
    select_hint: "Tap the recipes you want to work on.",
    selected: "selected",
    bulk_edit: "Edit one by one",
    trash_days: "Trash",
    trash_days_hint: "Deleted recipes stay in the trash for this many days, then they are deleted for good with their photos (1–365).",
    trash_title: "Trash",
    trash_none: "The trash is empty.",
    trash_empty: "Empty trash",
    trash_empty_confirm: "Delete all recipes in the trash with their photos for good?",
    restore: "Restore",
    purge_confirm: "Delete this recipe with its photos for good?",
    recipe_purged: "Recipe deleted for good.",
    nothing_selected: "Nothing selected.",
    queue_skip: "Skip",
    queue_stop: "Stop",

    nav_plan: "Plan",
    format_day_month: "%b %-d",
    plan_add: "Add a meal",
    plan_draft: "Drafts cannot be planned. Publish the recipe first.",
    plan_removed: "Removed from the plan.",
    plan_empty_day: "Nothing planned",
    plan_this_week: "This week",
    plan_prev_week: "Previous week",
    plan_next_week: "Next week",
    plan_remove_confirm: "Remove this meal from the plan?",
    plan_box: "Plan",
    plan_on_day: "Day",
    never_cooked: "Never cooked yet",
    add_to_plan: "Add to plan",
    recommendations: "Suggestions",
    recommendations_empty: "No suggestions yet. Publish a few recipes first.",
    plan_search: "Or search a recipe",
    plan_pick: "Plan it",
    wishes_title: "Wishes",
    wishes_empty: "No open wishes. Open a recipe and tap “I'd like this”.",
    wish_this: "I'd like this",
    wish_withdraw: "Withdraw my wish",
    wish_added: "Wish noted.",
    wish_withdrawn: "Wish withdrawn.",
    proposal_title: "Plan proposal",
    proposal_review: "Review",
    proposal_accept: "Accept",
    proposal_reject: "Reject",
    proposal_closed: "This proposal was already decided.",
    proposal_rejected: "Proposal rejected.",
    proposal_done: "This proposal was already decided. Ask the assistant for a new one if you like.",
    proposal_skip_hint: "Days that already have a meal are skipped when you accept.",

    nav_shopping: "Shopping",
    shopping_empty: "The list is empty. Make it from the plan or add items by hand.",
    shopping_generate: "Make list from plan",
    shopping_generate_hint: "Items you added by hand and ticked items stay.",
    shopping_this_week: "This week",
    shopping_next_week: "Next week",
    shopping_from_today: "only from today",
    shopping_add_placeholder: "e.g. 2 l milk",
    shopping_add_empty: "Type an item first.",
    shopping_pantry: "Check your pantry",
    shopping_pantry_hint: "Usually at home. Tick what you need to buy.",
    shopping_clear: "Remove ticked items",
    shopping_clear_confirm: "Remove all ticked items you added by hand?",
    shopping_cleared: "Ticked items removed.",
    shopping_nothing_planned: "Nothing is planned for these days.",
    shopping_manual: "added by hand",
    shopping_live: "Updates live",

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
    oauth_redirect_not_allowed: |uri| {
        format!("The redirect address {uri} is not allowed (DISHED_OAUTH_REDIRECT_URIS).")
    },
    granted_by: |name| format!("allowed by {name}"),
    import_upload_hint: |mb| {
        format!("Up to {mb} MB. Very large exports can go into the import folder instead.")
    },
    import_upload_too_large: |mb| {
        format!("The file is larger than {mb} MB. Put it into the import folder instead.")
    },
    import_folder_hint: |path| {
        format!(
            "ZIP files and unpacked exports in {path} on the server (in Docker: the import folder of the data volume)."
        )
    },
    import_progress: |seen, new, known| {
        let posts = if seen == 1 {
            "1 post read".to_string()
        } else {
            format!("{seen} posts read")
        };
        format!("{posts}: {new} new, {known} imported before.")
    },
    import_media: |photos, videos, failed| {
        let p = if photos == 1 {
            "1 photo".to_string()
        } else {
            format!("{photos} photos")
        };
        let v = if videos == 1 {
            "1 video".to_string()
        } else {
            format!("{videos} videos")
        };
        format!("{p} imported, {v} skipped, {failed} not readable.")
    },
    review_open: |n| {
        if n == 1 {
            "Review 1 draft".into()
        } else {
            format!("Review {n} drafts")
        }
    },
    review_counts: |ingredients, steps, photos| {
        let i = if ingredients == 1 {
            "1 ingredient".to_string()
        } else {
            format!("{ingredients} ingredients")
        };
        let s = if steps == 1 {
            "1 step".to_string()
        } else {
            format!("{steps} steps")
        };
        let p = if photos == 1 {
            "1 photo".to_string()
        } else {
            format!("{photos} photos")
        };
        format!("{i} · {s} · {p}")
    },
    weekday_short: |d| match d {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    },
    weekday_long: |d| match d {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    },
    week_label: |week, from, to| format!("Week {week} · {from} – {to}"),
    plan_added: |title, day| format!("{title} planned for {day}."),
    last_cooked: |day| format!("Last cooked: {day}"),
    planned_on: |days| format!("Planned: {days}"),
    wished_by: |names| format!("Wished by {names}"),
    proposal_open: |n| {
        if n == 1 {
            "The assistant proposed 1 meal for this week.".into()
        } else {
            format!("The assistant proposed {n} meals for this week.")
        }
    },
    proposal_accepted: |added, skipped| {
        let a = if added == 1 {
            "1 meal added".to_string()
        } else {
            format!("{added} meals added")
        };
        if skipped == 0 {
            format!("{a}.")
        } else {
            format!("{a}, {skipped} skipped (day already planned).")
        }
    },
    proposal_taken: |titles| format!("Already planned: {titles} – will be skipped"),
    reason: |r| match r {
        Reason::Wished(names) => format!("wished by {}", names.join(", ")),
        Reason::NeverCooked => "never cooked yet".into(),
        Reason::NotCookedFor(d) if *d >= 14 => format!("not cooked for {} weeks", d / 7),
        Reason::NotCookedFor(d) => format!("not cooked for {d} days"),
        Reason::RecentlyCooked(d) => format!("cooked {d} days ago"),
        Reason::Variety => "brings variety".into(),
        Reason::SimilarToWeek(tags) => format!("week already has {}", tags.join(", ")),
    },
    shopping_added: |n| {
        if n == 1 {
            "1 item added.".into()
        } else {
            format!("{n} items added.")
        }
    },
    shopping_generated: |n| {
        if n == 1 {
            "List made from 1 planned meal.".into()
        } else {
            format!("List made from {n} planned meals.")
        }
    },
    shopping_range: |from, to| format!("From the plan for {from} – {to}"),
    shopping_for: |titles| format!("for {titles}"),
    photo_count: |n| {
        if n == 1 {
            "1 photo".into()
        } else {
            format!("{n} photos")
        }
    },
    skipped_reason: |r| format!("Assistant: {r}"),
    untitled_post: |date| {
        if date.is_empty() {
            "Instagram post".into()
        } else {
            format!("Instagram post of {date}")
        }
    },
    import_restored: |n| {
        if n == 1 {
            "Photos restored for 1 skipped post.".into()
        } else {
            format!("Photos restored for {n} skipped posts.")
        }
    },
    drafts_work: |n| format!("Work through drafts ({n})"),
    queue_progress: |pos, of| format!("Recipe {pos} of {of}"),
    queue_done: |n| {
        if n == 1 {
            "Done: the recipe is through.".into()
        } else {
            format!("Done: all {n} recipes are through.")
        }
    },
    recipe_published: |title| format!("“{title}” published."),
    recipe_saved_draft: |title| format!("“{title}” saved as draft."),
    recipe_saved_named: |title| format!("“{title}” saved."),
    recipes_published: |n| {
        if n == 1 {
            "1 recipe published.".into()
        } else {
            format!("{n} recipes published.")
        }
    },
    recipes_trashed: |n| {
        if n == 1 {
            "1 recipe moved to the trash.".into()
        } else {
            format!("{n} recipes moved to the trash.")
        }
    },
    trash_link: |n| format!("Trash ({n})"),
    trash_intro: |days| {
        format!("Deleted recipes stay here for {days} days, then they are deleted for good.")
    },
    trashed_on: |deleted, gone| format!("Deleted on {deleted} · gone for good from {gone}"),
    recipe_restored: |title| format!("“{title}” restored."),
    trash_emptied: |n| {
        if n == 1 {
            "1 recipe deleted for good.".into()
        } else {
            format!("{n} recipes deleted for good.")
        }
    },
};
