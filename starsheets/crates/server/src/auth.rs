//! Accounts (live editing step 2): people sign in with a username and password kept on this
//! server (Argon2 hashes in STORE/.starsheets/users.json), or through the server owner's own
//! identity provider (single sign-on, oidc.rs), whose accounts are linked here by issuer and
//! subject. No sign-in through other companies.
//!
//! The first account is the owner's. It is made in the app with a setup code from the server's
//! log (or STARBASE_PASSWORD when set), so nobody else can claim a new server first. The owner
//! adds other people, or lets them make their own account (sign-up, off unless the owner turns
//! it on, optionally with a code). Everyone can change their own name, colour and password.

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use serde_json::{Map, Value, json};

use crate::store::{Store, now, random_hex};
use crate::{ended, kept_by_name};

pub const SESSION_DAYS: u64 = 30;

#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub username: String,
    pub name: String,
    pub colour: String,
    pub owner: bool,
    /// [`id_of`]: a later account of the same name has another.
    pub id: String,
}

impl User {
    pub fn json(&self) -> Value {
        json!({ "username": self.username, "name": self.name, "colour": self.colour, "owner": self.owner, "version": self.version() })
    }

    /// The version of the account details a settings window can edit (name, colour): a window
    /// sends it back as `If-Match` so a save made from older values is refused (409).
    pub fn version(&self) -> String {
        fingerprint(&[&self.name, &self.colour])
    }
}

/// A short stable fingerprint (FNV-1a, 64 bit) of some settings values: their "version".
pub fn fingerprint(parts: &[&str]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in p.bytes().chain(std::iter::once(0u8)) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

pub(crate) fn users_path(store: &Store) -> std::path::PathBuf {
    store.meta().join("users.json")
}

fn sessions_path(store: &Store) -> std::path::PathBuf {
    store.meta().join("sessions.json")
}

/// The accounts, from memory while users.json is unchanged (card 334: every request looked the
/// person up several times, each a read and parse of the file). The copy is checked against the
/// file's stamp on every call (snap.rs), so any change counts at once.
pub(crate) fn load(store: &Store) -> Vec<Map<String, Value>> {
    accounts(&store.load_json_kept(&users_path(store)))
}

/// What users.json holds, for an answer that must not be a guess: an error = it can't be read just
/// now, never "no accounts" (card 518).
pub(crate) fn records(store: &Store) -> std::io::Result<std::sync::Arc<Map<String, Value>>> {
    store.try_load_json_kept(&users_path(store))
}

/// The account called `username`.
pub(crate) fn entry<'a>(users: &'a [Map<String, Value>], username: &str) -> Option<&'a Map<String, Value>> {
    users.iter().find(|u| u.get("username").and_then(Value::as_str) == Some(username))
}

/// The accounts for a change: unreadable is an error, never "no accounts" (card 514).
pub(crate) fn load_to_change(store: &Store) -> Result<Vec<Map<String, Value>>, String> {
    store.try_load_json(&users_path(store)).map(|all| accounts(&all)).map_err(|e| e.to_string())
}

/// The accounts in `all`, what users.json holds.
pub(crate) fn accounts(all: &Map<String, Value>) -> Vec<Map<String, Value>> {
    all.get("users").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().filter_map(|u| u.as_object().cloned()).collect()
}

pub(crate) fn save(store: &Store, users: &[Map<String, Value>]) -> std::io::Result<()> {
    let mut all = store.load_json(&users_path(store));
    all.insert("users".into(), json!(users));
    store.save_json(&users_path(store), &Value::Object(all))
}

// ---------------------------------------------------------------- sign-up

/// Whether people may make their own account, and the code they need ("" = none).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Signup {
    pub on: bool,
    pub code: String,
}

pub fn signup(store: &Store) -> Signup {
    signup_in(&store.load_json_kept(&users_path(store)))
}

/// [`signup`] in `all`, what users.json holds.
pub(crate) fn signup_in(all: &Map<String, Value>) -> Signup {
    let s = all.get("signup");
    Signup {
        on: s.and_then(|s| s.get("on")).and_then(Value::as_bool).unwrap_or(false),
        code: s.and_then(|s| s.get("code")).and_then(Value::as_str).unwrap_or("").to_string(),
    }
}

pub fn set_signup(store: &Store, on: bool, code: &str) -> Result<Signup, String> {
    let code: String = code.trim().chars().filter(|c| !c.is_control()).take(64).collect();
    let mut all = store.load_json(&users_path(store));
    all.insert("signup".into(), json!({ "on": on, "code": code }));
    store.save_json(&users_path(store), &Value::Object(all)).map_err(|e| e.to_string())?;
    Ok(Signup { on, code })
}

/// Whether link cards may show a page preview (linkpreview.rs): off unless the owner turned it on.
pub fn link_preview(store: &Store) -> bool {
    let all = store.load_json_kept(&users_path(store));
    all.get("link_preview").and_then(|s| s.get("on")).and_then(Value::as_bool).unwrap_or(false)
}

pub fn set_link_preview(store: &Store, on: bool) -> Result<bool, String> {
    let mut all = store.load_json(&users_path(store));
    all.insert("link_preview".into(), json!({ "on": on }));
    store.save_json(&users_path(store), &Value::Object(all)).map_err(|e| e.to_string())?;
    Ok(on)
}

/// Whether sign-up may make an account now, with this code: only when the owner allows it
/// (never the owner's account).
pub fn signup_allowed(store: &Store, code: &str) -> Result<(), (u16, String)> {
    let all = records(store).map_err(|e| (503, e.to_string()))?;
    let s = signup_in(&all);
    if accounts(&all).is_empty() || !s.on {
        return Err((403, "This server doesn't let people make their own account. Ask the person who runs it to add you.".into()));
    }
    if !s.code.is_empty() && !crate::same(code.trim().as_bytes(), s.code.as_bytes()) {
        return Err((401, "That sign-up code isn't right.".into()));
    }
    Ok(())
}

/// Makes an account through sign-up (signup_allowed, then add).
#[cfg(test)]
pub fn sign_up(store: &Store, username: &str, name: &str, password: &str, code: &str) -> Result<User, (u16, String)> {
    signup_allowed(store, code)?;
    add(store, username, name, password).map_err(|e| (400, e))
}

pub(crate) fn to_user(u: &Map<String, Value>) -> User {
    let s = |k: &str| u.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    User {
        username: s("username"),
        name: s("name"),
        colour: s("colour"),
        owner: u.get("owner").and_then(Value::as_bool).unwrap_or(false),
        id: id_of(u),
    }
}

/// An account's saved colour (`#RRGGBB`), "" when there is no such account: version history
/// sends it with the author so every app shows the account's one colour.
pub fn colour_of(store: &Store, username: &str) -> String {
    load(store)
        .iter()
        .find(|u| u.get("username").and_then(Value::as_str) == Some(username))
        .and_then(|u| u.get("colour").and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

/// An account's stable id, made when the account is: it is not reused when a name is (a removed
/// account's name can be given to a new person). Accounts from before the id existed get
/// "c" + their creation stamp. "" when there is no such account.
pub fn account_id(store: &Store, username: &str) -> String {
    load(store).iter().find(|u| u.get("username").and_then(Value::as_str) == Some(username)).map(id_of).unwrap_or_default()
}

/// [`account_id`] of an account at hand.
pub(crate) fn id_of(u: &Map<String, Value>) -> String {
    match u.get("id").and_then(Value::as_str) {
        Some(id) => id.to_string(),
        None => format!("c{}", u.get("created").and_then(Value::as_i64).unwrap_or(0)),
    }
}

pub fn users(store: &Store) -> Vec<User> {
    load(store).iter().map(to_user).collect()
}

/// Whether the server has accounts. An error: nobody can tell now (card 518).
pub fn any_users(store: &Store) -> std::io::Result<bool> {
    Ok(!accounts(&*records(store)?).is_empty())
}

/// Card 702, for a server without accounts: whether it had some. Only what nothing but an account
/// leaves behind counts: not files put there first, not a server used with sign-in off, and not a
/// first account that couldn't be made. False also when a data folder isn't connected and so is empty.
pub(crate) fn had_accounts(store: &Store) -> bool {
    crate::spaces::try_json_strict(store, &users_path(store)).is_err() || sessions_path(store).exists() || crate::spaces::layout_path(store).exists()
}

// ---------------------------------------------------------------- passwords

/// The password hasher: Argon2's default (slow on purpose) cost in the server.
#[cfg(not(test))]
fn hasher() -> Argon2<'static> {
    Argon2::default()
}

/// Card 185, tests only: the cheapest cost Argon2 allows (8 KiB, one pass), so making a test
/// account does not cost 19 MiB and tens of milliseconds. Checking a password reads the cost
/// from the stored hash, so hashes made either way are checked the same way.
#[cfg(test)]
fn hasher() -> Argon2<'static> {
    let cheap = argon2::Params::new(8, 1, 1, None).expect("valid Argon2 cost");
    Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, cheap)
}

pub fn hash(password: &str) -> Result<String, String> {
    let mut salt = [0u8; 16];
    rand::fill(&mut salt[..]);
    let h: PasswordHash = hasher().hash_password_with_salt(password.as_bytes(), &salt).map_err(|e| e.to_string())?;
    Ok(h.to_string())
}

/// A password's hash for a new or changed password (checks it first). Slow on purpose (Argon2):
/// call it outside the store lock.
pub fn hash_new(password: &str) -> Result<String, String> {
    good_password(password)?;
    hash(password)
}

/// Checks `password` against a stored hash; with no hash (no such person), against a made-up one,
/// so a wrong username takes as long as a wrong password (nobody can find usernames by timing).
/// Slow on purpose (Argon2): call it outside the store lock.
pub fn verify(password: &str, stored: Option<&str>) -> bool {
    static DUMMY: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| hash(&random_hex(16)).unwrap_or_default());
    let too_long = password.len() > MAX_PASSWORD;
    let given = if too_long { "" } else { password };
    let ok = match stored.and_then(|s| PasswordHash::new(s).ok()) {
        Some(h) => Argon2::default().verify_password(given.as_bytes(), &h).is_ok(),
        None => {
            let _ = PasswordHash::new(&DUMMY).map(|h| Argon2::default().verify_password(given.as_bytes(), &h));
            false
        }
    };
    ok && !too_long && stored.is_some()
}

/// Someone's account and password hash, for checking a password outside the store lock. An error:
/// nobody can tell now, which is never "no such person" (card 518).
pub fn login_hash(store: &Store, username: &str) -> std::io::Result<Option<(User, String)>> {
    let users = accounts(&*records(store)?);
    let hash_of = |u: &Map<String, Value>| Some((to_user(u), u.get("hash").and_then(Value::as_str)?.to_string()));
    Ok(entry(&users, &username.trim().to_lowercase()).and_then(hash_of))
}

/// The hash of `username`'s password, None without one. A new password always gives another hash:
/// comparing two tells whether what was checked outside the store lock still holds inside it.
/// An error: nobody can tell now.
pub fn password_now(store: &Store, username: &str) -> std::io::Result<Option<String>> {
    Ok(entry(&accounts(&*records(store)?), username).and_then(password_in))
}

/// [`password_now`] in the account `u`.
pub(crate) fn password_in(u: &Map<String, Value>) -> Option<String> {
    u.get("hash").and_then(Value::as_str).filter(|h| !h.is_empty()).map(str::to_string)
}

/// Checks a username and password (slow on purpose: Argon2).
#[cfg(test)]
pub fn check(store: &Store, username: &str, password: &str) -> Option<User> {
    let found = login_hash(store, username).ok()?;
    if verify(password, found.as_ref().map(|(_, h)| h.as_str())) { found.map(|(u, _)| u) } else { None }
}

// ---------------------------------------------------------------- checks on what people type

pub fn clean_username(s: &str) -> Result<String, String> {
    let u = s.trim().to_lowercase();
    if !(2..=32).contains(&u.chars().count()) || !u.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) || u.starts_with('.') {
        return Err("A username is 2 to 32 letters, numbers, dots, dashes or underscores.".into());
    }
    Ok(u)
}

pub fn clean_display(s: &str) -> Result<String, String> {
    let n: String = s.trim().chars().filter(|c| !c.is_control()).take(60).collect();
    if n.is_empty() { Err("Please give a name.".into()) } else { Ok(n) }
}

/// The longest password accepted, in bytes (Argon2 work grows with it).
pub const MAX_PASSWORD: usize = 1024;

pub fn good_password(p: &str) -> Result<(), String> {
    if p.chars().count() < 8 {
        Err("Use at least 8 characters for the password.".into())
    } else if p.len() > MAX_PASSWORD {
        Err(format!("A password can be at most {MAX_PASSWORD} characters."))
    } else {
        Ok(())
    }
}

fn clean_colour(s: &str) -> Option<String> {
    let s = s.trim();
    (s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())).then(|| s.to_uppercase())
}

// ---------------------------------------------------------------- changing accounts

/// Adds an account (the first one is the owner's).
#[cfg(test)]
pub fn add(store: &Store, username: &str, name: &str, password: &str) -> Result<User, String> {
    check_new(store, username, name)?;
    add_hashed(store, username, name, hash_new(password)?)
}

/// Checks a new account's username and name before the (slow) password hash is made.
pub fn check_new(store: &Store, username: &str, name: &str) -> Result<(), String> {
    let username = clean_username(username)?;
    clean_display(name)?;
    let users = load_to_change(store)?;
    if entry(&users, &username).is_some() {
        return Err("That username is taken.".into());
    }
    kept_by_name::new_name(store, &username)?;
    if !users.is_empty() { kept_by_name::no_left_overs(store, &username) } else { Ok(()) }
}

/// Adds an account with a password hash from hash_new (the first account is the owner's).
pub fn add_hashed(store: &Store, username: &str, name: &str, hash: String) -> Result<User, String> {
    let username = clean_username(username)?;
    let name = clean_display(name)?;
    // Card 514: unreadable is an error, never "nobody has the name" (or "the first account").
    let mut users = accounts(&store.try_load_json(&users_path(store)).map_err(|e| e.to_string())?);
    if users.iter().any(|u| u.get("username").and_then(Value::as_str) == Some(username.as_str())) {
        return Err("That username is taken.".into());
    }
    kept_by_name::new_name(store, &username)?;
    // The first account is the server's owner setting it up (again): what is there is theirs.
    let owner = users.is_empty();
    if !owner {
        kept_by_name::no_left_overs(store, &username)?;
    }
    let colour = starbase_design::people::css(starbase_design::people::person_colour(&username));
    let mut u = Map::new();
    u.insert("username".into(), json!(username));
    u.insert("name".into(), json!(name));
    u.insert("colour".into(), json!(colour));
    u.insert("owner".into(), json!(owner));
    u.insert("hash".into(), json!(hash));
    u.insert("created".into(), json!(now() as i64));
    u.insert("id".into(), json!(random_hex(8)));
    let user = to_user(&u);
    users.push(u);
    save(store, &users).map_err(|e| e.to_string())?;
    Ok(user)
}

/// Card 514: a change was saved, but the sign-ins it should end could not be read or saved.
fn still_signed_in(done: &str) -> String {
    format!("{done}, but the other devices may not all be signed out: that couldn't be saved. Do it once more.")
}

/// Changes someone's name, colour or password (`None` leaves it).
#[cfg(test)]
pub fn update(store: &Store, username: &str, name: Option<&str>, colour: Option<&str>, password: Option<&str>) -> Result<User, String> {
    let user = update_hashed(store, username, name, colour, password.map(hash_new).transpose()?)?;
    if password.is_some() { sign_out_after_password(store, username, true).map(|()| user) } else { Ok(user) }
}

/// Changes someone's name, colour or password hash (from hash_new; `None` leaves it). After a
/// new password the caller also signs them out ([`sign_out_after_password`]).
pub fn update_hashed(store: &Store, username: &str, name: Option<&str>, colour: Option<&str>, hash: Option<String>) -> Result<User, String> {
    let mut users = load_to_change(store)?;
    let u = users.iter_mut().find(|u| u.get("username").and_then(Value::as_str) == Some(username)).ok_or("No such person.")?;
    if let Some(n) = name {
        u.insert("name".into(), json!(clean_display(n)?));
    }
    if let Some(c) = colour {
        u.insert("colour".into(), json!(clean_colour(c).ok_or("That isn't a colour.")?));
    }
    if let Some(h) = hash {
        u.insert("hash".into(), json!(h));
    }
    let user = to_user(u);
    save(store, &users).map_err(|e| e.to_string())?;
    Ok(user)
}

/// After a new password was saved: `username` is signed out everywhere and, unless `keep_link`,
/// their single sign-on link goes. Both are tried whatever becomes of the other (card 514).
pub fn sign_out_after_password(store: &Store, username: &str, keep_link: bool) -> Result<(), String> {
    let out = end_all_sessions(store, username).map_err(|_| still_signed_in("The new password is saved"));
    let link = if keep_link { Ok(()) } else { drop_links(store, username) };
    out.and(link.map_err(|_| "The new password is saved, but the single sign-on link couldn't be removed just now. Do it once more.".into()))
}

/// Takes `username` out of `all`, what users.json held when this removal began (card 514: never
/// read a second time). Only the account goes here: what is kept under its name, the sign-ins
/// first of all, goes after it ([`kept_by_name::forget`]). A sign-in names its account by username
/// ([`session_user`]), so one left behind would open the next account of that name: nobody gets
/// the name until it is gone.
pub fn remove_from(store: &Store, mut all: Map<String, Value>, username: &str) -> Result<(), String> {
    let mut users = accounts(&all);
    let before = users.len();
    users.retain(|u| u.get("username").and_then(Value::as_str) != Some(username) || u.get("owner").and_then(Value::as_bool) == Some(true));
    if users.len() == before {
        return Err("That person can't be removed.".into());
    }
    all.insert("users".into(), json!(users));
    store.save_json(&users_path(store), &Value::Object(all)).map_err(|e| e.to_string())
}

/// Card 702: the server's first account goes again, because the files folder couldn't be made ready
/// for it. Only while it is the only one.
pub(crate) fn forget_first(store: &Store, username: &str) -> std::io::Result<()> {
    let mut all = store.try_load_json(&users_path(store))?;
    let users = accounts(&all);
    if users.len() != 1 || users[0].get("username").and_then(Value::as_str) != Some(username) {
        return Err(std::io::Error::other("it isn't the only account"));
    }
    all.insert("users".into(), json!([]));
    store.save_json(&users_path(store), &Value::Object(all))
}

#[cfg(test)]
pub fn remove(store: &Store, username: &str) -> Result<(), String> {
    remove_from(store, store.load_json(&users_path(store)), username)?;
    crate::avatar::remove(store, username);
    end_all_sessions(store, username).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- single sign-on (oidc.rs)

/// Whether account `u` is linked to the sign-in `sub` at identity provider `iss`.
fn has_link(u: &Map<String, Value>, iss: &str, sub: &str) -> bool {
    u.get("oidc").and_then(Value::as_array).is_some_and(|links| {
        links.iter().any(|l| l.get("iss").and_then(Value::as_str) == Some(iss) && l.get("sub").and_then(Value::as_str) == Some(sub))
    })
}

/// The account linked to a provider's sign-in (issuer and subject: never by email or username,
/// which anyone could set to someone else's at their provider). The link is kept on the account
/// itself, so it goes when the account is removed.
pub fn linked(store: &Store, iss: &str, sub: &str) -> std::io::Result<Option<User>> {
    Ok(accounts(&*records(store)?).iter().find(|u| has_link(u, iss, sub)).map(to_user))
}

/// Whether `username` has a single sign-on link.
#[cfg(test)]
pub fn is_linked(store: &Store, username: &str) -> bool {
    link_of(store, username).is_some()
}

/// A single sign-on link: the provider's sign-in (issuer and subject, what the account is found
/// by) and, only to show the owner in People, what the provider called the person at their last
/// sign-in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub iss: String,
    pub sub: String,
    pub email: String,
    pub username: String,
}

impl Link {
    /// What the provider called the person at their last sign-in: the email, else the username.
    pub fn known(&self) -> &str {
        if self.email.is_empty() { &self.username } else { &self.email }
    }
}

/// The provider's sign-in `username` is linked to.
pub fn link_of(store: &Store, username: &str) -> Option<Link> {
    link_in(entry(&load(store), username)?)
}

/// [`link_of`] in the account `u`.
pub(crate) fn link_in(u: &Map<String, Value>) -> Option<Link> {
    let l = u.get("oidc")?.as_array()?.first()?;
    let s = |k: &str| l.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Some(Link { iss: l.get("iss")?.as_str()?.to_string(), sub: l.get("sub")?.as_str()?.to_string(), email: s("email"), username: s("username") })
}

/// Keeps what the provider calls the person (email, preferred username) on the link `username`
/// signed in with, for People. Never used to find an account. Saved only when it changed.
pub fn note_link_names(store: &Store, username: &str, iss: &str, sub: &str, email: &str, at_provider: &str) -> Result<(), String> {
    let clean = |s: &str| s.trim().chars().filter(|c| !c.is_control()).take(200).collect::<String>();
    let (email, at_provider) = (clean(email), clean(at_provider));
    let mut users = load_to_change(store)?;
    let Some(l) = users
        .iter_mut()
        .find(|u| u.get("username").and_then(Value::as_str) == Some(username))
        .and_then(|u| u.get_mut("oidc"))
        .and_then(Value::as_array_mut)
        .and_then(|links| {
            links.iter_mut().find(|l| l.get("iss").and_then(Value::as_str) == Some(iss) && l.get("sub").and_then(Value::as_str) == Some(sub))
        })
    else {
        return Ok(());
    };
    if l.get("email").and_then(Value::as_str) == Some(email.as_str()) && l.get("username").and_then(Value::as_str) == Some(at_provider.as_str()) {
        return Ok(());
    }
    l["email"] = json!(email);
    l["username"] = json!(at_provider);
    save(store, &users).map_err(|e| e.to_string())
}

/// Removes `username`'s single sign-on link, whatever it is (a new password was set, so the
/// account can still be signed in to).
pub fn drop_links(store: &Store, username: &str) -> Result<(), String> {
    let mut users = load(store);
    let u = users.iter_mut().find(|u| u.get("username").and_then(Value::as_str) == Some(username)).ok_or("No such person.")?;
    if u.remove("oidc").is_some() {
        save(store, &users).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Links `username` to a provider's sign-in (one link per account; a new one replaces it).
pub fn link(store: &Store, username: &str, iss: &str, sub: &str) -> Result<User, String> {
    let mut users = load_to_change(store)?;
    if users.iter().any(|u| has_link(u, iss, sub) && u.get("username").and_then(Value::as_str) != Some(username)) {
        return Err("That sign-in is already linked to another account.".into());
    }
    let u = users.iter_mut().find(|u| u.get("username").and_then(Value::as_str) == Some(username)).ok_or("No such person.")?;
    u.insert("oidc".into(), json!([{ "iss": iss, "sub": sub }]));
    let user = to_user(u);
    save(store, &users).map_err(|e| e.to_string())?;
    Ok(user)
}

/// Why an account with no password keeps its link (it couldn't sign in at all without it).
pub const NO_PASSWORD_UNLINK: &str = "This account has no password, so it signs in only through single sign-on: removing the link would lock it out. Set a password first (your picture › Sign-in and security › Set a password), then remove the link.";

/// Removes `username`'s single sign-on link. An account with no password keeps its link: it
/// couldn't sign in at all otherwise.
pub fn unlink(store: &Store, username: &str) -> Result<(), String> {
    let mut users = load_to_change(store)?;
    let u = users.iter_mut().find(|u| u.get("username").and_then(Value::as_str) == Some(username)).ok_or("No such person.")?;
    if u.get("hash").and_then(Value::as_str).is_none_or(str::is_empty) {
        return Err(NO_PASSWORD_UNLINK.into());
    }
    u.remove("oidc");
    save(store, &users).map_err(|e| e.to_string())?;
    // Sessions made through that sign-in end now, not when they run out.
    end_sso_sessions(store, username).map_err(|_| still_signed_in("The link is removed"))?;
    Ok(())
}

/// Makes `username` an owner or not because of STARBASE_OIDC_OWNER_GROUP. Only takes away
/// what the group gave: an owner made with the setup code stays one, whatever group the
/// sign-in they link is in (so linking can't lock them out). Never takes it from the last owner
/// (nobody could manage the server then). Unchanged: the account as it is.
pub fn set_owner_by_group(store: &Store, username: &str, owner: bool) -> Result<User, String> {
    let mut users = load_to_change(store)?;
    let owners = users.iter().filter(|u| u.get("owner").and_then(Value::as_bool) == Some(true)).count();
    let u = users.iter_mut().find(|u| u.get("username").and_then(Value::as_str) == Some(username)).ok_or("No such person.")?;
    let was = u.get("owner").and_then(Value::as_bool).unwrap_or(false);
    let from_group = u.get("owner_from").and_then(Value::as_str) == Some("group");
    if was == owner || (was && (owners <= 1 || !from_group)) {
        return Ok(to_user(u));
    }
    u.insert("owner".into(), json!(owner));
    if owner {
        u.insert("owner_from".into(), json!("group"));
    } else {
        u.remove("owner_from");
    }
    let user = to_user(u);
    save(store, &users).map_err(|e| e.to_string())?;
    Ok(user)
}

/// A username made from what the provider calls the person (`wanted`), free on this server:
/// lower case, only the characters usernames allow, a number added when it is taken.
pub fn free_username(store: &Store, wanted: &str) -> String {
    let mut base: String = wanted
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '-' })
        .collect::<String>()
        .trim_start_matches('.')
        .chars()
        .take(28)
        .collect();
    if base.chars().count() < 2 {
        base = format!("user{base}");
    }
    // Only looks (card 514): [`add_linked`] checks the name against the accounts it saves.
    let Ok(all) = store.try_load_json(&users_path(store)) else { return base };
    let taken: Vec<String> = accounts(&all).iter().map(|u| to_user(u).username).collect();
    for n in 1..=taken.len() + 100 {
        let name = if n == 1 { base.clone() } else { format!("{base}{n}") };
        if taken.contains(&name) || kept_by_name::new_name(store, &name).is_err() {
            continue;
        }
        if taken.is_empty() {
            return name;
        }
        // A name with left-overs of a removed account is as good as taken (card 512). A list that
        // can't be read would refuse every other name too: the looking ends, add_linked says why.
        match kept_by_name::left_overs(store, &name) {
            Ok(left) if left.is_empty() => return name,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    base
}

/// Adds an account for someone signing in through single sign-on: linked to their provider's
/// sign-in, with no password (password sign-in always fails for it). Owner only when asked
/// (`owner`: the provider says they are in STARBASE_OIDC_OWNER_GROUP).
pub fn add_linked(store: &Store, wanted: &str, name: &str, iss: &str, sub: &str, owner: bool) -> Result<User, String> {
    let username = free_username(store, wanted);
    let name = clean_display(name).or_else(|_| clean_display(&username))?;
    let mut users = accounts(&store.try_load_json(&users_path(store)).map_err(|e| e.to_string())?);
    if users.iter().any(|u| has_link(u, iss, sub)) {
        return Err("That sign-in is already linked to another account.".into());
    }
    let username = clean_username(&username)?;
    if users.iter().any(|u| u.get("username").and_then(Value::as_str) == Some(username.as_str())) {
        return Err("That username is taken.".into());
    }
    kept_by_name::new_name(store, &username)?;
    if !users.is_empty() {
        kept_by_name::no_left_overs(store, &username)?;
    }
    let colour = starbase_design::people::css(starbase_design::people::person_colour(&username));
    let mut u = Map::new();
    u.insert("username".into(), json!(username));
    u.insert("name".into(), json!(name));
    u.insert("colour".into(), json!(colour));
    u.insert("owner".into(), json!(owner));
    if owner {
        u.insert("owner_from".into(), json!("group"));
    }
    u.insert("oidc".into(), json!([{ "iss": iss, "sub": sub }]));
    u.insert("created".into(), json!(now() as i64));
    u.insert("id".into(), json!(random_hex(8)));
    let user = to_user(&u);
    users.push(u);
    save(store, &users).map_err(|e| e.to_string())?;
    Ok(user)
}

// ---------------------------------------------------------------- sessions

pub(crate) fn token_hash(token: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// A new sign-in for `username`: the cookie value.
pub fn new_session(store: &Store, username: &str) -> std::io::Result<String> {
    new_session_with(store, username, None)
}

/// When a session (a stored one) stops being kept: an ended single sign-on session is kept
/// until it can't be renewed any more.
fn kept_until(v: &Value) -> f64 {
    let f = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    f("expires").max(f("renew_until"))
}

/// A session made through single sign-on.
pub struct SsoSession<'a> {
    /// The provider's ID token, for signing out there too.
    pub id_token: &'a str,
    /// How long it lasts, in seconds.
    pub secs: u64,
    /// The provider checked who it was just now (oidc::Start::fresh).
    pub fresh: bool,
}

/// A new sign-in. Through single sign-on it is marked as such: it lasts `secs`, then can be
/// renewed at the provider (without a password) until SESSION_DAYS are up.
pub fn new_session_with(store: &Store, username: &str, sso: Option<SsoSession>) -> std::io::Result<String> {
    let token = random_hex(32);
    let t = now();
    let path = sessions_path(store);
    let mut sessions = store.load_json(&path);
    ended::without(&path, &mut sessions);
    // Sessions from before accounts (a bare expiry time) and expired ones go.
    sessions.retain(|_, v| kept_until(v) > t);
    let days = (SESSION_DAYS * 86400) as f64;
    let mut s = json!({ "user": username, "expires": t + days, "made": t });
    if let Some(sso) = sso {
        s["id_token"] = json!(sso.id_token);
        s["sso"] = json!(true);
        s["fresh"] = json!(sso.fresh);
        s["expires"] = json!(t + (sso.secs as f64).min(days));
        s["renew_until"] = json!(t + days);
    }
    sessions.insert(token_hash(&token), s);
    save_sessions(store, sessions)?;
    Ok(token)
}

/// The sign-ins as they are now: an error when the list can't be read.
fn read_sessions(store: &Store) -> std::io::Result<Map<String, Value>> {
    let path = sessions_path(store);
    let mut sessions = store.try_load_json(&path)?;
    ended::without(&path, &mut sessions);
    Ok(sessions)
}

fn save_sessions(store: &Store, sessions: Map<String, Value>) -> std::io::Result<()> {
    let (path, sessions) = (sessions_path(store), Value::Object(sessions));
    store.save_json_unrelated(&path, &sessions)?;
    ended::saved(&path, sessions.as_object().unwrap_or(&Map::new()));
    Ok(())
}

/// The sign-ins, for a check that only looks: a read that fails counts as "not signed in" and
/// does not stop this request from saving a sign-in later (card 514).
fn look_sessions(store: &Store) -> Map<String, Value> {
    read_sessions(store).unwrap_or_default()
}

/// The sign-ins that are good now, by hash. An error: nobody can tell (the list can't be read, is
/// damaged, or is missing although there was one).
pub(crate) fn sessions_now(store: &Store) -> std::io::Result<std::collections::HashSet<String>> {
    let (path, t) = (sessions_path(store), now());
    let mut sessions = crate::spaces::try_json_strict(store, &path)?;
    ended::without(&path, &mut sessions);
    Ok(sessions.into_iter().filter(|(_, v)| v.get("expires").and_then(Value::as_f64).unwrap_or(0.0) > t).map(|(hash, _)| hash).collect())
}

/// A session made through single sign-on, still valid: when it was made.
pub fn sso_session_made(store: &Store, token: &str) -> Option<f64> {
    let sessions = look_sessions(store);
    let s = sessions.get(&token_hash(token))?;
    let valid = s.get("expires").and_then(Value::as_f64).unwrap_or(0.0) > now();
    (valid && s.get("sso").and_then(Value::as_bool) == Some(true)).then(|| s.get("made").and_then(Value::as_f64).unwrap_or(0.0))
}

/// A session made through single sign-on, still valid: when it ends (the app renews it at the
/// provider shortly before).
pub fn sso_session_expires(store: &Store, token: &str) -> Option<f64> {
    let sessions = look_sessions(store);
    let s = sessions.get(&token_hash(token))?;
    let expires = s.get("expires").and_then(Value::as_f64).unwrap_or(0.0);
    (expires > now() && s.get("sso").and_then(Value::as_bool) == Some(true)).then_some(expires)
}

/// A session made through a fresh single sign-on (the provider asked who it was again), still
/// valid: when it was made.
pub fn fresh_sso_session_made(store: &Store, token: &str) -> Option<f64> {
    let sessions = look_sessions(store);
    let fresh = sessions.get(&token_hash(token))?.get("fresh").and_then(Value::as_bool) == Some(true);
    if fresh { sso_session_made(store, token) } else { None }
}

/// Whether a session made through single sign-on has ended (STARBASE_OIDC_SESSION_HOURS) but
/// may be renewed at the provider: the app then goes there without asking.
pub fn session_renewable(store: &Store, token: &str) -> bool {
    let sessions = look_sessions(store);
    let Some(s) = sessions.get(&token_hash(token)) else { return false };
    let t = now();
    s.get("sso").and_then(Value::as_bool) == Some(true)
        && s.get("expires").and_then(Value::as_f64).unwrap_or(0.0) <= t
        && s.get("renew_until").and_then(Value::as_f64).unwrap_or(0.0) > t
        && s.get("user").and_then(Value::as_str).is_some_and(|u| users(store).iter().any(|x| x.username == u))
}

/// The provider's ID token of a session that came through single sign-on.
pub fn session_id_token(store: &Store, token: &str) -> Option<String> {
    look_sessions(store).get(&token_hash(token))?.get("id_token")?.as_str().map(str::to_string)
}

/// Ends one sign-in. The browser forgets its cookie whatever happens here, and the sign-in counts
/// no more ([`ended`]); the list is tried once more, then it is logged (card 514). Its open lines
/// end either way: that was asked for, and no page loses anything by it (lines.rs). An error: the
/// end couldn't be saved.
pub fn end_session(store: &Store, token: &str) -> std::io::Result<()> {
    let (path, hash) = (sessions_path(store), token_hash(token));
    let _room = store.making_room();
    let end = || {
        // Also one that has ended here but is still in the list.
        let mut sessions = store.try_load_json(&path)?;
        if sessions.remove(&hash).is_some() {
            ended::without(&path, &mut sessions);
            save_sessions(store, sessions)?;
        }
        Ok::<(), std::io::Error>(())
    };
    let done = end().or_else(|_| end());
    if let Err(e) = &done {
        eprintln!("the end of a sign-in could not be saved: {e}");
        ended::add(&path, [hash.clone()]);
    }
    crate::lines::end(store, &[hash]);
    done
}

/// Ends the sign-ins `which` picks, and then their open lines (lines.rs). An error: the list
/// couldn't be read, or be saved without them.
fn end_where(store: &Store, which: impl Fn(&Value) -> bool) -> std::io::Result<()> {
    let path = sessions_path(store);
    let mut sessions = store.try_load_json(&path)?;
    let gone: Vec<String> = sessions.iter().filter(|(_, v)| which(v)).map(|(hash, _)| hash.clone()).collect();
    if gone.is_empty() {
        return Ok(());
    }
    sessions.retain(|_, v| !which(v));
    ended::without(&path, &mut sessions);
    let _room = store.making_room();
    let saved = save_sessions(store, sessions);
    if saved.is_err() {
        ended::add(&path, gone.iter().cloned());
    }
    crate::lines::end(store, &gone);
    saved
}

/// Signs `username` out everywhere, desktop apps included. An error: it couldn't all be read or
/// saved (card 514); the caller says so.
pub fn end_all_sessions(store: &Store, username: &str) -> std::io::Result<()> {
    // Desktop apps connected to the account too (devices.rs).
    let devices = crate::devices::remove_all(store, username);
    end_where(store, |v| v.get("user").and_then(Value::as_str) == Some(username))?;
    devices
}

/// Ends `username`'s sessions made through single sign-on (password ones stay).
pub fn end_sso_sessions(store: &Store, username: &str) -> std::io::Result<()> {
    // Desktop apps allowed from such a session go with them (devices.rs).
    let devices = crate::devices::remove_sso(store, username);
    end_where(store, |v| v.get("user").and_then(Value::as_str) == Some(username) && v.get("sso").and_then(Value::as_bool) == Some(true))?;
    devices
}

/// Who a session cookie belongs to.
pub fn session_user(store: &Store, token: &str) -> Option<User> {
    let username = session_name(&look_sessions(store), token)?;
    users(store).into_iter().find(|u| u.username == username)
}

/// Whose session it is, by the list `sessions`; None when it has ended.
fn session_name(sessions: &Map<String, Value>, token: &str) -> Option<String> {
    let s = sessions.get(&token_hash(token)).filter(|s| s.get("expires").and_then(Value::as_f64).unwrap_or(0.0) > now())?;
    s.get("user").and_then(Value::as_str).map(str::to_string)
}

/// Whether a session is over: its time is up, or its account is gone. An error: nobody can tell
/// now, and then nothing may be ended for it (card 518).
pub(crate) fn session_over(store: &Store, token: &str) -> std::io::Result<bool> {
    let Some(username) = session_name(&read_sessions(store)?, token) else { return Ok(true) };
    Ok(entry(&accounts(&*records(store)?), &username).is_none())
}

/// Whether the list of sign-ins can be read now: a code is used up only when a sign-in can follow.
pub(crate) fn sessions_readable(store: &Store) -> bool {
    store.try_load_json(&sessions_path(store)).is_ok()
}

// ---------------------------------------------------------------- the setup code

/// The shortest setup code accepted in STARBASE_PASSWORD.
pub const MIN_SETUP_CODE: usize = 12;

/// Why a setup code given in STARBASE_PASSWORD is too easy to guess (None: it's fine). The
/// server refuses to start with one, so nobody else can claim a new server first.
pub fn weak_setup_code(code: &str) -> Option<String> {
    let code = code.trim();
    if code.eq_ignore_ascii_case("change-me") {
        Some("STARBASE_PASSWORD is still \"change-me\", the example from the instructions. Remove it (a random setup code is then printed in the log) or set your own long one.".into())
    } else if code.chars().count() < MIN_SETUP_CODE {
        Some(format!(
            "STARBASE_PASSWORD is too short to be a safe setup code: use at least {MIN_SETUP_CODE} characters, or remove it (a random setup code is then printed in the log)."
        ))
    } else {
        None
    }
}

/// The setup code given in STARBASE_PASSWORD, if any.
pub fn given_setup_code() -> Option<String> {
    crate::setting("STARBASE_PASSWORD").map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// The code that makes the owner account on a new server: STARBASE_PASSWORD when set, else one
/// made on first start and kept in STORE/.starsheets/setup-code.
pub fn setup_code(store: &Store) -> String {
    if let Some(given) = given_setup_code() {
        return given;
    }
    let path = store.meta().join("setup-code");
    if let Ok(s) = std::fs::read_to_string(&path) {
        return s.trim().to_string();
    }
    let made = random_hex(MIN_SETUP_CODE / 2);
    let _ = std::fs::create_dir_all(store.meta());
    let _ = std::fs::write(&path, format!("{made}\n"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        let dir = crate::testapp::temp_folder("starsheets-auth");
        std::fs::create_dir_all(&dir).unwrap();
        Store { root: dir, keep: 2, spaces: false }
    }

    #[test]
    fn accounts_and_sessions() {
        let s = store();
        assert!(add(&s, "x", "X", "longenough").is_err(), "short username");
        assert!(add(&s, "james", "James", "short").is_err(), "short password");
        let owner = add(&s, " James ", "James", "correct horse").unwrap();
        assert!(owner.owner && owner.username == "james");
        let other = add(&s, "aurelie", "Aurélie", "another one").unwrap();
        assert!(
            !other.owner && other.colour == starbase_design::people::css(starbase_design::people::person_colour("aurelie")),
            "a new account's colour comes from its username"
        );
        let renamed = update(&s, "aurelie", Some("Aurélie R"), None, None).unwrap();
        assert_eq!(renamed.colour, other.colour, "a rename keeps the colour");
        assert_eq!(colour_of(&s, "aurelie"), other.colour);
        assert_eq!(colour_of(&s, "nobody"), "");
        update(&s, "aurelie", Some("Aurélie"), None, None).unwrap();
        assert!(add(&s, "JAMES", "Again", "whatever12").is_err(), "taken");
        assert!(check(&s, "james", "wrong password").is_none());
        assert_eq!(check(&s, "James", "correct horse").unwrap().username, "james");
        let token = new_session(&s, "aurelie").unwrap();
        assert_eq!(session_user(&s, &token).unwrap().name, "Aurélie");
        update(&s, "aurelie", Some("A."), Some("#00ff00"), None).unwrap();
        assert_eq!(session_user(&s, &token).unwrap().colour, "#00FF00");
        update(&s, "aurelie", None, None, Some("a new password")).unwrap();
        assert!(session_user(&s, &token).is_none(), "a new password signs out everywhere");
        assert!(remove(&s, "james").is_err(), "the owner stays");
        remove(&s, "aurelie").unwrap();
        assert_eq!(users(&s).len(), 1);
        // Sign-up: off by default, the code when one is set, never touching the people list.
        assert_eq!(sign_up(&s, "newbie", "New", "long enough", "").unwrap_err().0, 403);
        set_signup(&s, true, " letmein ").unwrap();
        assert_eq!(sign_up(&s, "newbie", "New", "long enough", "wrong").unwrap_err().0, 401);
        let n = sign_up(&s, "newbie", "New", "long enough", "letmein").unwrap();
        assert!(!n.owner);
        assert_eq!(signup(&s), Signup { on: true, code: "letmein".into() });
        set_signup(&s, true, "").unwrap();
        sign_up(&s, "second", "Two", "long enough", "").unwrap();
        assert_eq!(users(&s).len(), 3, "saving people keeps the sign-up setting and vice versa");
        assert!(signup(&s).on);
        // Desktop apps allowed from a single sign-on session go when those sessions do (unlink,
        // left the allowed group); the others stay.
        let (sso, plain) =
            (crate::devices::new_token(&s, "second", "A", true).unwrap(), crate::devices::new_token(&s, "second", "B", false).unwrap());
        end_sso_sessions(&s, "second").unwrap();
        assert!(crate::devices::user_of(&s, &sso).is_none() && crate::devices::user_of(&s, &plain).is_some());
        // Passwords: at most MAX_PASSWORD bytes; an unknown username is simply wrong.
        let long = "x".repeat(MAX_PASSWORD + 1);
        assert!(add(&s, "longpw", "Long", &long).is_err());
        assert!(update(&s, "second", None, None, Some(&long)).is_err());
        assert!(check(&s, "second", &long).is_none());
        assert!(check(&s, "nobody", "long enough").is_none());
        assert!(!verify("long enough", None) && !verify("long enough", Some("not a hash")));
        let _ = std::fs::remove_dir_all(&s.root);
    }

    #[test]
    fn setup_codes_that_are_too_easy() {
        assert!(weak_setup_code("change-me").is_some());
        assert!(weak_setup_code(" CHANGE-ME ").is_some());
        assert!(weak_setup_code("short-code1").is_some(), "11 characters");
        assert!(weak_setup_code("a-long-enough-code").is_none());
        let s = store();
        assert_eq!(setup_code(&s).len(), MIN_SETUP_CODE, "a made-up code is long enough too");
        assert!(weak_setup_code(&setup_code(&s)).is_none());
        let _ = std::fs::remove_dir_all(&s.root);
    }
}
