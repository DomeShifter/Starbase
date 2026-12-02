//! Who is signed in, from the server's `api/info` reply: the name that signs comments and tracked
//! changes, in the "Name (username)" form the server records, so the comment card, its history dot
//! and the account avatar all take the account's one colour (`starbase_design::ui::account_colour`).

/// The signed-in account: `author` signs work; `name`, `username` and `colour` are for the share
/// panel. Registers the account's saved colour with the design crate (built once, reused).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Me {
    pub author: String,
    pub name: String,
    pub username: String,
    pub colour: String,
}

pub fn from_info(info: &serde_json::Value) -> Option<Me> {
    let user = &info["user"];
    let username = user["username"].as_str().unwrap_or("").trim().to_string();
    let name = user["name"].as_str().filter(|n| !n.trim().is_empty()).or(Some(username.as_str()).filter(|u| !u.is_empty()))?;
    let name = name.trim().to_string();
    let saved = user["colour"].as_str().unwrap_or("");
    // The shared account menu's rows (card 155): password kind and owner.
    starbase_design::account::remember(info["sso"]["password"].as_bool().unwrap_or(true), user["owner"].as_bool().unwrap_or(false));
    starbase_design::ui::know_person(&username, saved);
    let author = if username.is_empty() || name == username { name.clone() } else { format!("{name} ({username})") };
    let colour = starbase_design::ui::account_css(if username.is_empty() { &name } else { &username });
    Some(Me { author, name, username, colour })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    /// A new Docs comment was signed "WordCraft User" in a hashed pink: the signed-in name and the
    /// account's saved colour must reach the comment author.
    #[test]
    fn signed_in_account_signs_comments_in_its_colour() {
        let info = serde_json::json!({"user": {"username": "ada", "name": "Ada Lovelace", "colour": "#D93025"}});
        let me = from_info(&info).expect("signed in");
        assert_eq!(me.author, "Ada Lovelace (ada)");
        assert_eq!(starbase_design::ui::account_css(&me.author), "#D93025");
        assert_eq!(me.colour, "#D93025");
        assert!(from_info(&serde_json::json!({})).is_none());
    }
}
