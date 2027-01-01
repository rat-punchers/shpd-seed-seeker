// SPDX-License-Identifier: GPL-3.0-or-later

use adw::prelude::*;
use gtk::glib;

use super::super::ui::{note, paste_button};

pub(super) struct ShareWidgets {
    pub group: adw::PreferencesGroup,
    pub invite: adw::ExpanderRow,
    pub entry: adw::PasswordEntryRow,
    pub join_button: gtk::Button,
    pub destination: gtk::Label,
}

pub(super) fn build_share(page: &adw::PreferencesPage) -> ShareWidgets {
    let group = adw::PreferencesGroup::builder()
        .title("Private Searches")
        .build();
    let host = adw::ActionRow::builder()
        .title("Host a Search")
        .action_name("app.environments")
        .activatable(true)
        .build();
    host.add_prefix(&gtk::Image::from_icon_name("network-workgroup-symbolic"));
    host.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    group.add(&host);
    let invite = adw::ExpanderRow::builder().title("Join by Link").build();
    invite.add_prefix(&gtk::Image::from_icon_name("insert-link-symbolic"));
    group.add(&invite);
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
    invite.add_row(&entry);
    let review = adw::ActionRow::builder()
        .title("Only join trusted hosts")
        .subtitle("The host can see your IP address.")
        .build();
    let destination = note("");
    destination.set_visible(false);
    destination.set_selectable(true);
    destination.set_margin_start(12);
    destination.set_margin_end(12);
    destination.set_margin_bottom(12);
    let preview = gtk::ListBoxRow::builder()
        .child(&destination)
        .activatable(false)
        .selectable(false)
        .focusable(false)
        .build();
    destination
        .bind_property("visible", &preview, "visible")
        .sync_create()
        .build();
    invite.add_row(&preview);
    review.add_suffix(&join_button);
    invite.add_row(&review);
    page.add(&group);
    invite.connect_expanded_notify(glib::clone!(
        #[weak]
        entry,
        move |invite| {
            if invite.is_expanded() {
                entry.grab_focus();
            } else {
                entry.set_text("");
            }
        }
    ));
    ShareWidgets {
        group,
        invite,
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
