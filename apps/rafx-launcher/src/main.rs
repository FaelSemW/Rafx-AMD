//! Rafx: the launcher.

// No console window in the release build: the launcher is a window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod bundle;
mod deps;
mod discord;
mod game;
mod kuromi;
mod runner;
mod screens;
mod settings;
mod system;
mod theme;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1160.0, 720.0])
            .with_min_inner_size([980.0, 640.0])
            .with_decorations(false)
            .with_icon(kuromi::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "RAFx AMD",
        options,
        Box::new(|cc| Ok(Box::new(app::RafxApp::new(cc)))),
    )
}
