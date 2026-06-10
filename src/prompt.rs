use crate::util;

pub fn render(last_status: i32) -> String {
    let dir = util::display_dir();
    if util::plain() {
        if last_status != 0 {
            format!("{} ~> ", dir)
        } else {
            format!("{} > ", dir)
        }
    } else {
        let emoji = match util::local_hour() {
            5..=10 => "🌱",
            11..=16 => "☁️",
            17..=20 => "🌇",
            _ => "🌙",
        };
        let rain = if last_status != 0 { "☂️" } else { "" };
        format!("{} {}{} ", dir, emoji, rain)
    }
}
