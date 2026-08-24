use jiff::civil::Date;

use crate::day;

pub const FALLBACK: &str = "---\ndate: {{date}}\n---\n\n{{carry}}\n";

/// Five fields, substituted once, when a note is created. Everything else in
/// the file is copied through, and no note is ever rendered twice.
pub fn render(template: &str, date: Date, carry: &str) -> String {
    template
        .replace("{{date}}", &day::iso(date))
        .replace("{{weekday}}", day::weekday(date))
        .replace("{{week}}", &day::iso_week(date).to_string())
        .replace("{{year}}", &format!("{:04}", date.year()))
        .replace("{{carry}}", carry)
}

pub fn carries(template: &str) -> bool {
    template.contains("{{carry}}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitutes_every_field() {
        let date = Date::new(2026, 8, 21).unwrap();
        let rendered = render(
            "{{date}} {{weekday}} w{{week}} {{year}}\n{{carry}}\n",
            date,
            "- [ ] carried",
        );
        assert_eq!(rendered, "2026-08-21 friday w34 2026\n- [ ] carried\n");
    }

    #[test]
    fn a_template_without_the_field_carries_nothing() {
        assert!(!carries("---\ndate: {{date}}\n---\n"));
        assert!(carries(FALLBACK));
    }
}
