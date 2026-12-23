// SPDX-License-Identifier: GPL-3.0-or-later

//! The GPU's presence in the results pane: the tag beside the live search
//! rate, and the one-time note.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use adw::prelude::*;
use shpd_seedfinder_session::gpu::GpuStatus;

use super::search::{Intro, SearchGpu, SearchReport};
use super::setting::tag_description;

const INTRO: &str = "Sped up by your GPU. Results stay the same.";

type ReportHandler = Box<dyn Fn(Option<SearchReport>)>;

pub struct GpuIndicator {
    pub tag: gtk::Label,
    toasts: adw::ToastOverlay,
    search: RefCell<SearchGpu>,
    /// The report the handler last heard.
    reported: Cell<Option<SearchReport>>,
    intro: RefCell<Intro>,
    /// The note, while it may still be on screen.
    note: RefCell<Option<adw::Toast>>,
    on_report: RefCell<Option<ReportHandler>>,
    on_intro: RefCell<Option<Box<dyn Fn()>>>,
}

impl GpuIndicator {
    pub fn new(toasts: &adw::ToastOverlay) -> Self {
        let tag = gtk::Label::builder()
            .label("GPU")
            .css_classes(["tag"])
            .valign(gtk::Align::Start)
            .visible(false)
            .build();
        let indicator = Self {
            tag,
            toasts: toasts.clone(),
            search: RefCell::default(),
            reported: Cell::new(None),
            intro: RefCell::default(),
            note: RefCell::new(None),
            on_report: RefCell::new(None),
            on_intro: RefCell::new(None),
        };
        indicator.set_device(None);
        indicator
    }

    /// Runs when the search has something new to say about the GPU, with
    /// `None` once a new search starts or the results go.
    pub fn connect_report(&self, handler: impl Fn(Option<SearchReport>) + 'static) {
        self.on_report.replace(Some(Box::new(handler)));
    }

    /// Runs when the note is shown, which happens once ever.
    pub fn connect_intro(&self, handler: impl Fn() + 'static) {
        self.on_intro.replace(Some(Box::new(handler)));
    }

    /// Names the device in the tag's description.
    pub fn set_device(&self, name: Option<&str>) {
        let description = tag_description(name);
        self.tag.set_tooltip_text(Some(&description));
        self.tag
            .update_property(&[gtk::accessible::Property::Label(&description)]);
    }

    pub fn begin_search(&self) {
        self.dismiss_note();
        self.change(SearchGpu::begin);
    }

    /// Takes in one poll of the running session. `on_screen` is whether the
    /// results are in view in the active window.
    pub fn poll(&self, status: GpuStatus, on_screen: bool) {
        self.change(|search| search.poll(status));
        let in_view = on_screen && self.search.borrow().is_screening();
        if self.intro.borrow_mut().is_due(in_view, Instant::now()) {
            let note = adw::Toast::new(INTRO);
            self.toasts.add_toast(note.clone());
            self.note.replace(Some(note));
            if let Some(handler) = self.on_intro.borrow().as_ref() {
                handler();
            }
        }
    }

    pub fn reopen_search(&self) {
        self.change(SearchGpu::reopen);
    }

    /// The note stays: a fast search ends before anyone has read it.
    pub fn end_search(&self) {
        self.change(SearchGpu::end);
    }

    pub fn reset(&self) {
        self.dismiss_note();
        self.change(SearchGpu::reset);
    }

    pub fn forget_failure(&self) {
        self.change(SearchGpu::forget_failure);
    }

    /// Whoever has used the switch, or read the note, needs no note.
    pub fn retire_intro(&self) {
        self.intro.borrow_mut().mark_seen();
        self.dismiss_note();
    }

    fn dismiss_note(&self) {
        if let Some(note) = self.note.take() {
            note.dismiss();
        }
    }

    fn change(&self, change: impl FnOnce(&mut SearchGpu)) {
        let (report, screening) = {
            let mut search = self.search.borrow_mut();
            change(&mut search);
            (search.report(), search.is_screening())
        };
        self.tag.set_visible(screening);
        if self.reported.replace(report) != report
            && let Some(handler) = self.on_report.borrow().as_ref()
        {
            handler(report);
        }
    }
}
