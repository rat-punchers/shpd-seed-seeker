// SPDX-License-Identifier: GPL-3.0-or-later

use adw::prelude::*;
use gtk::glib;

use super::super::ui::{note, paste_button};

pub(super) struct ShareWidgets {
    pub entry: adw::PasswordEntryRow,
    pub join_button: gtk::Button,
    pub destination: gtk::Label,
}

pub(super) fn build_share(page: &adw::PreferencesPage, invite: &gtk::ToggleButton) -> ShareWidgets {
    let group = adw::PreferencesGroup::builder()
        .title("Join by Invitation")
        .description("Only connect to a host you trust. The host can see your IP address.")
        .build();
    let entry = adw::PasswordEntryRow::builder()
        .title("Share link or local address")
        .enable_undo(false)
        .build();
    let join_button = gtk::Button::builder()
        .label("Join")
        .css_classes(["suggested-action"])
        .valign(gtk::Align::Center)
        .sensitive(false)
        .build();
    entry.add_suffix(&paste_button(&entry));
    group.set_header_suffix(Some(&join_button));
    group.add(&entry);
    let destination = note("");
    destination.set_visible(false);
    destination.set_selectable(true);
    group.add(&destination);
    page.add(&group);
    group.set_visible(false);
    invite.connect_toggled(glib::clone!(
        #[weak]
        group,
        #[weak]
        entry,
        move |invite| {
            group.set_visible(invite.is_active());
            if invite.is_active() {
                entry.grab_focus();
            } else {
                entry.set_text("");
            }
        }
    ));
    ShareWidgets {
        entry,
        join_button,
        destination,
    }
}

/// Preview the origin only, omitting the room and the private join fragment.
/// The native cluster engine still decides whether it accepts the target.
fn origin(text: &str) -> Option<String> {
    let raw = text.trim();
    if raw.is_empty() || raw.len() > 4096 || raw.chars().any(char::is_whitespace) {
        return None;
    }
    let raw = if raw.contains("://") {
        raw.to_owned()
    } else if raw.parse::<std::net::Ipv4Addr>().is_ok() {
        format!("http://{raw}:46003")
    } else {
        format!("http://{raw}")
    };
    let uri = glib::Uri::parse(&raw, glib::UriFlags::NONE).ok()?;
    let host = uri.host()?;
    if host.is_empty()
        || uri.userinfo().is_some()
        || !matches!(uri.scheme().as_str(), "http" | "https")
        || !matches!(uri.path().as_str(), "" | "/" | "/join")
        || uri.fragment().is_some_and(|hash| {
            uri.path() != "/join" || hash.strip_prefix("join=").is_none_or(str::is_empty)
        })
        || uri
            .query()
            .is_some_and(|query| uri.fragment().is_none() || !query.starts_with("room="))
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b":.-_".contains(&c))
    {
        return None;
    }
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let port = if uri.port() < 0 {
        String::new()
    } else {
        format!(":{}", uri.port())
    };
    Some(format!("{}://{host}{port}", uri.scheme()))
}

impl ShareWidgets {
    pub(super) fn update(&self, helping: bool) {
        let text = self.entry.text();
        let host = origin(&text);
        self.join_button.set_sensitive(!helping && host.is_some());
        self.destination
            .set_visible(!text.trim().is_empty() && !helping);
        if let Some(host) = host {
            self.destination.remove_css_class("error");
            let warning = if host.starts_with("http://") {
                " · Unencrypted"
            } else {
                ""
            };
            self.destination
                .set_label(&format!("Host · {host}{warning}"));
        } else {
            self.destination.add_css_class("error");
            self.destination
                .set_label("Enter a helper link or a local address such as 192.168.1.20:46003.");
        }
    }
}

#[test]
fn invitation_previews_show_the_host_without_the_private_fragment() {
    assert_eq!(
        origin("192.168.1.20").as_deref(),
        Some("http://192.168.1.20:46003")
    );
    assert_eq!(
        origin("https://example.test:444/join?room=abc#join=private").as_deref(),
        Some("https://example.test:444")
    );
    for bad in [
        "",
        "https://user@host/join",
        "https://example.test/#host=private",
        "https://example.test/join#join=",
        "https://example.test/join?room=abc",
        "file:///etc",
        "not a link",
        "https://example.com/more",
    ] {
        assert_eq!(origin(bad), None);
    }
}
