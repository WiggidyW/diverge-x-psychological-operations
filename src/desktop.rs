//! The desktop: one virtual display in the container, holding one
//! browser, which the frontend streams.
//!
//! The rules:
//!
//! 1. **Nothing runs while nobody looks.** The display, the window
//!    manager and the browser are started when a person opens the
//!    frontend, and stopped [`GRACE`] after the last one leaves. A
//!    browser is most of what this tool could ever hold in memory, and
//!    is held only while it is looked at. **And nothing runs while
//!    there is nothing to show**: a tool that waits for another to
//!    register the X App has no browser, since a person has nothing
//!    to do in one, and X's sign-in page there would only ask them to
//!    sign in before it is time.
//! 2. **The display is `Xvnc`**, display [`DISPLAY`], serving VNC on
//!    the loopback at [`VNC_PORT`] with no password: the frontend is
//!    the only way to it, and the civilization's `frontend` grant is its
//!    gate. It is shared, so every open page sees the one desktop.
//! 3. **A window manager, `openbox`, and nothing else**: no session
//!    bus, no panel. It opens the browser's window maximized and with
//!    no frame, by the image's settings, and gives a frame to a window
//!    X opens beside it, so a person can move and close it.
//! 4. **The browser is what the tool's mode says**: see [`shown`]. In
//!    the modes [`Mode::XApp`] and [`Mode::Credits`] it is X's
//!    developer console, in a profile of its own, since the account
//!    that registers an X App and pays for it need not be the account
//!    an agent is. Otherwise it is x.com, in the agent's profile.
//! 5. **A change of mode is followed at once**: to another address by
//!    sending the browser there, and to another profile by starting
//!    the browser again.
//! 6. **The browser is sent to an address through its control port**,
//!    on the loopback: a new tab is opened at the address, and every
//!    other is closed.
//! 7. **What ends while someone looks is started again**: the browser
//!    after [`AGAIN`], the window manager at once, and with the
//!    display, everything.
//! 8. **The browser is asked to end, and not killed**, so that it
//!    writes its cookies down. Its profile is then kept, and put back
//!    before the browser next starts with it: see
//!    [`profile`](crate::profile). The console's is kept once an X
//!    App is saved, and stays in the container no longer than its
//!    browser runs.
//! 9. **The program is not the container's first process.** A browser
//!    leaves processes behind it when it ends, which only the first
//!    process can clear away, and this program does not: the image
//!    runs it beneath `tini`, which does.

use std::io::Write as _;
use std::process::Stdio;
use std::sync::{PoisonError, RwLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tokio::process::{Child, Command};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;

use crate::gate::Mode;
use crate::profile::Which;
use crate::state::{Shared, State};
use crate::x::client::encoded;

/// The display.
pub const DISPLAY: &str = ":1";

/// Where the display serves VNC, on the loopback.
pub const VNC_PORT: u16 = 5901;

/// Where the browser is told what to do, on the loopback: rule 6.
pub const CONTROL_PORT: u16 = 9222;

/// How long after the last person leaves everything is stopped: rule
/// 1.
const GRACE: Duration = Duration::from_secs(30);

/// How long after the browser ends it is started again: rule 7.
const AGAIN: Duration = Duration::from_secs(3);

/// X's developer console.
pub const CONSOLE: &str = "https://console.x.com/";

/// X, where a person signs in.
pub const SIGN_IN: &str = "https://x.com/";

/// X, as the account sees it.
pub const HOME: &str = "https://x.com/home";

/// The browser's profile at X's console: rule 4.
pub const CONSOLE_PROFILE: &str = "/root/x-app";

/// The agent's profile: rule 4.
pub const PROFILE: &str = "/root/account";

/// The browser: Alpine's Chromium itself, and not its launcher, which
/// would choose a profile of its own for a browser run as root.
const BROWSER: &str = "/usr/lib/chromium/chromium";

/// What the browser shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The profile it runs with.
    pub profile: &'static str,
    /// The address it is at.
    pub address: String,
}

/// What the browser shows in a mode, where it shows anything: rules
/// 1 and 4.
pub fn shown(mode: Mode) -> Option<Shown> {
    match mode {
        // The console, to register the App at, or to add credits at.
        Mode::XApp | Mode::Credits => Some(Shown { profile: CONSOLE_PROFILE, address: CONSOLE.to_string() }),
        Mode::Account => Some(Shown { profile: PROFILE, address: SIGN_IN.to_string() }),
        // Scrolled for, it is what it is when idle, so nothing reloads.
        // Delivered for, it is at the front post's page: see `showing`.
        Mode::Idle | Mode::Scroll | Mode::Deliver => Some(Shown { profile: PROFILE, address: HOME.to_string() }),
        Mode::Starting | Mode::Waiting => None,
    }
}

/// What the browser shows now: what its mode says, and while the
/// write queue is delivered, the page of the front post there.
pub fn showing(state: &State) -> Option<Shown> {
    let mode = *state.mode.borrow();
    let mut shown = shown(mode)?;
    if mode == Mode::Deliver
        && let Some(front) = state.front.lock().unwrap_or_else(PoisonError::into_inner).as_deref()
    {
        shown.address = crate::deliver::address(front);
    }
    Some(shown)
}

/// What the browser is started with. Each of these either is needed
/// in a container, or lowers the memory it holds and breaks nothing a
/// person does at X. Site isolation is left on.
pub fn started_with(shown: &Shown) -> Vec<String> {
    let mut arguments: Vec<String> = [
        // A browser run as root, in a container that is its sandbox.
        "--no-sandbox",
        // The container's shared memory is small.
        "--disable-dev-shm-usage",
        // Cookies are kept so that the profile can be put back anywhere.
        "--password-store=basic",
        "--no-first-run",
        "--no-default-browser-check",
        // No process for a GPU there is none of.
        "--disable-gpu",
        // Nothing fetched or kept that no person asked for.
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-sync",
        // No renderer kept warm, no page kept for Back, no process of
        // its own for sound, and none for the address bar's list:
        // measured, the last two are 54 MB between them.
        "--disable-features=SpareRendererForSitePerProcess,BackForwardCache,Translate,MediaRouter,AudioServiceOutOfProcess,WebUIOmniboxPopup",
        "--disk-cache-size=67108864",
        "--window-position=0,0",
        "--window-size=1280,800",
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    arguments.push(format!("--user-data-dir={}", shown.profile));
    arguments.push("--remote-debugging-address=127.0.0.1".to_string());
    arguments.push(format!("--remote-debugging-port={CONTROL_PORT}"));
    arguments.push(shown.address.clone());
    arguments
}

/// What has become of the desktop so far, for the frontend to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    /// Whether the display is up.
    pub display: bool,
    /// The browser: `stopped`, `starting`, `running`, `restarting` or
    /// `failed`.
    pub browser: &'static str,
    /// What there is to say of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// The desktop, as the rest of the program holds it.
pub struct Desktop {
    /// How many people have the frontend open.
    pub viewers: watch::Sender<usize>,
    /// Whether the console's profile is in use: from its browser's
    /// start until that browser has ended and the profile is kept.
    pub console: watch::Sender<bool>,
    status: RwLock<Status>,
    /// The page the browser is at, in a test: what [`Desktop::page`]
    /// answers in the browser's place.
    #[cfg(test)]
    pub shows: std::sync::Mutex<Option<String>>,
}

impl Default for Desktop {
    fn default() -> Desktop {
        Desktop {
            viewers: watch::Sender::new(0),
            console: watch::Sender::new(false),
            status: RwLock::new(Status { display: false, browser: "stopped", detail: None }),
            #[cfg(test)]
            shows: std::sync::Mutex::new(None),
        }
    }
}

impl Desktop {
    /// What has become of it.
    pub fn status(&self) -> Status {
        self.status.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The page the browser is at, as HTML: what a person sees, as
    /// the browser holds it at this moment.
    pub async fn page(&self) -> Result<String, String> {
        #[cfg(test)]
        if let Some(shows) = self.shows.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Ok(shows);
        }
        captured().await
    }

    fn say(&self, display: bool, browser: &'static str, detail: Option<String>) {
        *self.status.write().unwrap_or_else(PoisonError::into_inner) = Status { display, browser, detail };
    }
}

/// A person who has the frontend open, for as long as this is held.
pub struct Viewer<'a>(&'a Desktop);

impl<'a> Viewer<'a> {
    /// One more person looks.
    pub fn came(desktop: &'a Desktop) -> Viewer<'a> {
        desktop.viewers.send_modify(|viewers| *viewers += 1);
        Viewer(desktop)
    }
}

impl Drop for Viewer<'_> {
    fn drop(&mut self) {
        self.0.viewers.send_modify(|viewers| *viewers = viewers.saturating_sub(1));
    }
}

/// What cannot be said to anyone is written where a container's log is
/// read.
fn log(why: &str) {
    let _ = writeln!(std::io::stderr(), "{why}");
}

/// A program of the desktop, on the display, saying nothing.
fn program(name: &str) -> Command {
    let mut command = Command::new(name);
    command.env("DISPLAY", DISPLAY).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    command
}

/// The browser's control port, asked: rule 6.
async fn control(method: reqwest::Method, path: &str) -> Result<Value, String> {
    let http = reqwest::Client::builder().no_proxy().build().map_err(|error| error.to_string())?;
    let answered = http.request(method, format!("http://127.0.0.1:{CONTROL_PORT}{path}")).send().await.map_err(|error| format!("the browser is not running, or is not ready: {error}"))?;
    let text = answered.text().await.map_err(|error| error.to_string())?;
    Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

/// Send the browser to `address`: rule 6.
pub async fn go(address: &str) -> Result<(), String> {
    let before = control(reqwest::Method::GET, "/json/list").await?;
    let opened = control(reqwest::Method::PUT, &format!("/json/new?{}", encoded(address))).await?;
    let Some(new) = opened.get("id").and_then(Value::as_str) else { return Err("the browser would not open the address".to_string()) };
    for tab in before.as_array().into_iter().flatten() {
        if let (Some(id), Some("page")) = (tab.get("id").and_then(Value::as_str), tab.get("type").and_then(Value::as_str))
            && id != new
        {
            let _ = control(reqwest::Method::GET, &format!("/json/close/{id}")).await;
        }
    }
    Ok(())
}

/// One thing asked of a page over the browser's control connection,
/// and what it answered.
async fn told<S>(socket: &mut S, id: u64, method: &str, params: Value) -> Result<Value, String>
where
    S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    use futures_util::{SinkExt as _, StreamExt as _};
    let lost = |error: tokio_tungstenite::tungstenite::Error| format!("the browser's control connection was lost: {error}");
    socket.send(Message::text(serde_json::json!({ "id": id, "method": method, "params": params }).to_string())).await.map_err(lost)?;
    loop {
        let message = socket.next().await.ok_or_else(|| "the browser ended its control connection".to_string())?.map_err(lost)?;
        let Message::Text(text) = message else { continue };
        let Ok(said) = serde_json::from_str::<Value>(text.as_str()) else { continue };
        // What the browser says unasked is not this answer.
        if said.get("id").and_then(Value::as_u64) != Some(id) {
            continue;
        }
        return match said.get("error") {
            Some(error) => Err(format!("the browser would not answer `{method}`: {error}")),
            None => Ok(said.get("result").cloned().unwrap_or(Value::Null)),
        };
    }
}

/// The page the browser is at, as HTML, read through its control port:
/// rule 6. The document is asked for as it stands, and nothing is run
/// in the page.
async fn captured() -> Result<String, String> {
    let tabs = control(reqwest::Method::GET, "/json/list").await?;
    let socket = tabs.as_array().into_iter().flatten().find(|tab| tab.get("type").and_then(Value::as_str) == Some("page")).and_then(|tab| tab.get("webSocketDebuggerUrl")).and_then(Value::as_str);
    let Some(socket) = socket else { return Err("the browser has no page open".to_string()) };
    let (mut socket, _) = tokio_tungstenite::connect_async(socket).await.map_err(|error| format!("the browser's page could not be reached: {error}"))?;
    let document = told(&mut socket, 1, "DOM.getDocument", serde_json::json!({ "depth": 0 })).await?;
    let Some(root) = document.pointer("/root/nodeId").and_then(Value::as_u64) else { return Err("the browser gave no document for its page".to_string()) };
    let page = told(&mut socket, 2, "DOM.getOuterHTML", serde_json::json!({ "nodeId": root })).await?;
    let _ = futures_util::SinkExt::close(&mut socket).await;
    page.get("outerHTML").and_then(Value::as_str).map(str::to_string).ok_or_else(|| "the browser gave no HTML for its page".to_string())
}

/// Ask a program to end, and wait for it; one that does not is
/// killed. Rule 8.
async fn ended(mut child: Child) {
    if let Some(id) = child.id() {
        let _ = Command::new("kill").args(["-TERM", &id.to_string()]).status().await;
    }
    if tokio::time::timeout(Duration::from_secs(10), child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
}

/// Stop the browser, and do with its profile what rule 8 says.
async fn closed(state: &State, child: Child, was: &Shown) {
    ended(child).await;
    over_with(state, was).await;
}

/// The browser that showed `was` has ended: its profile is kept, as
/// rule 8 says.
async fn over_with(state: &State, was: &Shown) {
    if was.profile == PROFILE {
        crate::profile::kept(state, Which::Account).await;
    } else {
        let registering = *state.mode.borrow() == Mode::XApp;
        crate::profile::console_ended(state, registering).await;
        state.desktop.console.send_replace(false);
    }
}

/// Resolves once nobody has looked for [`GRACE`]: rule 1.
async fn left(state: &State) {
    let mut viewers = state.desktop.viewers.subscribe();
    loop {
        if viewers.wait_for(|viewers| *viewers == 0).await.is_err() {
            return std::future::pending().await;
        }
        tokio::select! {
            () = tokio::time::sleep(GRACE) => {
                if *viewers.borrow() == 0 {
                    return;
                }
            }
            _ = viewers.changed() => {}
        }
    }
}

/// The browser's end, waited for, where there is one.
async fn over(browser: &mut Option<(Child, Shown)>) {
    match browser.as_mut() {
        Some((child, _)) => {
            let _ = child.wait().await;
        }
        None => std::future::pending().await,
    }
}

/// The desktop, from the first person's coming to the last one's
/// leaving: rules 2 to 8.
async fn session(state: &State) -> Result<(), String> {
    let desktop = &state.desktop;
    desktop.say(false, "starting", None);
    // Rule 2.
    let mut display = program("Xvnc")
        .args([DISPLAY, "-geometry", "1280x800", "-depth", "24", "-SecurityTypes", "None", "-localhost", "-AlwaysShared", "-SendPrimary=0", "-SetPrimary=0", "-rfbport", &VNC_PORT.to_string()])
        .spawn()
        .map_err(|error| format!("the display could not be started: {error}"))?;
    let mut up = false;
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(("127.0.0.1", VNC_PORT)).await.is_ok() {
            up = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if !up {
        return Err("the display did not come up".to_string());
    }
    // Rule 3.
    let mut manager = program("openbox").spawn().map_err(|error| format!("the window manager could not be started: {error}"))?;
    let mut mode = state.mode.subscribe();
    let mut browser: Option<(Child, Shown)> = None;
    let mut wait = Duration::ZERO;
    let outcome = loop {
        // Rules 4 and 5. With nothing to show, everything is stopped: rule 1.
        mode.borrow_and_update();
        let Some(wanted) = showing(state) else { break Ok(()) };
        match browser.as_mut() {
            Some((_, current)) if current.profile == wanted.profile => {
                if current.address != wanted.address {
                    if let Err(why) = go(&wanted.address).await {
                        log(&why);
                    }
                    current.address = wanted.address;
                }
            }
            _ => {
                if let Some((child, was)) = browser.take() {
                    closed(state, child, &was).await;
                }
                tokio::time::sleep(wait).await;
                // Rule 8: each profile is put back where it is kept.
                let console = wanted.profile != PROFILE;
                if console {
                    desktop.console.send_replace(true);
                }
                crate::profile::restored(state, if console { Which::Console } else { Which::Account }).await;
                match program(BROWSER).args(started_with(&wanted)).spawn() {
                    Ok(child) => {
                        desktop.say(true, "running", None);
                        browser = Some((child, wanted));
                    }
                    Err(error) => {
                        if console {
                            over_with(state, &wanted).await;
                        }
                        break Err(format!("the browser could not be started: {error}"));
                    }
                }
            }
        }
        tokio::select! {
            // Rule 7.
            _ = display.wait() => break Err("the display ended".to_string()),
            _ = manager.wait() => match program("openbox").spawn() {
                Ok(again) => manager = again,
                Err(error) => break Err(format!("the window manager ended, and could not be started again: {error}")),
            },
            () = over(&mut browser) => {
                // It has ended, by itself: its profile is kept as when it is stopped.
                if let Some((_, was)) = browser.take() {
                    over_with(state, &was).await;
                }
                desktop.say(true, "restarting", Some("the browser ended, and is being started again".to_string()));
                wait = AGAIN;
            }
            _ = mode.changed() => wait = Duration::ZERO,
            // Rule 1.
            () = left(state) => break Ok(()),
        }
    };
    if let Some((child, was)) = browser.take() {
        closed(state, child, &was).await;
    }
    let _ = manager.kill().await;
    let _ = display.kill().await;
    outcome
}

/// The desktop, for the container's life: rule 1. It is begun once,
/// when the program starts.
pub async fn run(state: Shared) {
    let mut viewers = state.desktop.viewers.subscribe();
    let mut mode = state.mode.subscribe();
    loop {
        // Rule 1: until someone looks, and there is something to show them.
        while !(*viewers.borrow_and_update() > 0 && shown(*mode.borrow_and_update()).is_some()) {
            tokio::select! {
                changed = viewers.changed() => if changed.is_err() { return },
                changed = mode.changed() => if changed.is_err() { return },
            }
        }
        match session(&state).await {
            Ok(()) => state.desktop.say(false, "stopped", None),
            Err(why) => {
                log(&format!("the desktop failed: {why}"));
                state.desktop.say(false, "failed", Some(why));
                tokio::time::sleep(AGAIN).await;
            }
        }
    }
}

/// The memory the container holds, at most held, and may hold, in
/// bytes, as the kernel accounts it: what the image's `memory` is to
/// be set by.
pub async fn memory() -> Value {
    let read = |name: &'static str| async move { tokio::fs::read_to_string(format!("/sys/fs/cgroup/{name}")).await.ok().and_then(|text| text.trim().parse::<u64>().ok()) };
    serde_json::json!({ "used": read("memory.current").await, "peak": read("memory.peak").await, "limit": read("memory.max").await })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_is_what_the_mode_says() {
        // Rule 4: the console has a profile of its own.
        assert_eq!(shown(Mode::XApp), Some(Shown { profile: "/root/x-app", address: "https://console.x.com/".to_string() }));
        // And so has the adding of credits: the same profile, so the same sign-in.
        assert_eq!(shown(Mode::Credits), shown(Mode::XApp));
        assert_eq!(shown(Mode::Account), Some(Shown { profile: "/root/account", address: "https://x.com/".to_string() }));
        assert_eq!(shown(Mode::Idle), Some(Shown { profile: "/root/account", address: "https://x.com/home".to_string() }));
        // Scrolled for, the browser is where it is when idle, so nothing reloads.
        assert_eq!(shown(Mode::Scroll), shown(Mode::Idle));
        // Rule 1: a tool that waits, or has not looked yet, shows no browser.
        assert_eq!((shown(Mode::Waiting), shown(Mode::Starting)), (None, None));
    }

    #[test]
    fn the_browser_is_started_with_its_profile_its_address_and_its_control_port() {
        let arguments = started_with(&shown(Mode::XApp).expect("a browser"));
        assert_eq!(arguments.last().map(String::as_str), Some("https://console.x.com/"));
        assert!(arguments.iter().any(|argument| argument.starts_with("--disable-features=") && argument.contains("AudioServiceOutOfProcess") && argument.contains("WebUIOmniboxPopup")));
        for needed in ["--no-sandbox", "--user-data-dir=/root/x-app", "--remote-debugging-address=127.0.0.1", "--remote-debugging-port=9222", "--password-store=basic", "--disable-gpu"] {
            assert!(arguments.iter().any(|argument| argument == needed), "{needed}");
        }
        // Site isolation is not turned off, and neither is the compiler X's pages need.
        assert!(!arguments.iter().any(|argument| argument.contains("site-per-process") || argument.contains("IsolateOrigins") || argument.contains("site-isolation") || argument.contains("lite-mode") || argument.contains("jitless")));
        assert!(started_with(&shown(Mode::Idle).expect("a browser")).contains(&"--user-data-dir=/root/account".to_string()));
    }

    #[test]
    fn a_person_who_looks_is_counted_until_they_leave() {
        let desktop = Desktop::default();
        assert_eq!((*desktop.viewers.borrow(), desktop.status()), (0, Status { display: false, browser: "stopped", detail: None }));
        let first = Viewer::came(&desktop);
        let second = Viewer::came(&desktop);
        assert_eq!(*desktop.viewers.borrow(), 2);
        drop(first);
        drop(second);
        assert_eq!(*desktop.viewers.borrow(), 0);
    }
}
