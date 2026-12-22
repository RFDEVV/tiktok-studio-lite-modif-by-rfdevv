use super::*;

mod audio_mixer;
mod live_feed;
pub(in crate::app) use live_feed::FeedCssEditor;
mod panels;
mod widgets;

pub(crate) use widgets::configure_studio_theme;
use widgets::paint_telemetry_pill;
pub(in crate::app) use widgets::{
    dock_button, layer_menu_items, modal_footer_sep, modal_primary_button, modal_secondary_button,
    paint_count_pill, paint_keyboard_focus_ring, paint_status_pill, show_studio_modal,
    text_input_focused,
};
