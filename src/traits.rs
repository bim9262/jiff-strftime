//! Formatting Jiff values with format items.

use core::borrow::Borrow;

use jiff::{
    Timestamp, ZonedDateTime, civil,
    tz::{Offset, TimeZone},
};

use crate::locales::default_locale;

use super::{DelayedFormat, Item, Locale, StrftimeItems};

/// Constructs delayed formatting inputs for Jiff date and time types.
///
/// ```
/// use jiff_strftime::JiffStrftime as _;
/// use jiff::civil::date;
///
/// let date = date(2024, 2, 9);
/// assert_eq!(date.format("%F").to_string(), "2024-02-09");
/// ```
pub trait JiffStrftime: Sized {
    /// Creates delayed formatting inputs from a strftime format string.
    fn format<'f>(&self, fmt: &'f str) -> DelayedFormat<StrftimeItems<'f>> {
        self.format_with_items(StrftimeItems::new(fmt))
    }

    /// Creates delayed formatting inputs from an iterator of format items.
    fn format_with_items<'f, I, B>(&self, items: I) -> DelayedFormat<I>
    where
        I: Iterator<Item = B> + Clone,
        B: Borrow<Item<'f>>,
    {
        self.format_localized_with_items(items, default_locale())
    }

    /// Creates delayed formatting inputs using a locale-specific format string.
    fn format_localized<'f>(
        &self,
        fmt: &'f str,
        locale: Locale,
    ) -> DelayedFormat<StrftimeItems<'f>> {
        self.format_localized_with_items(StrftimeItems::new_with_locale(fmt, locale), locale)
    }

    /// Creates delayed formatting inputs from format items and a locale.
    fn format_localized_with_items<'f, I, B>(&self, items: I, locale: Locale) -> DelayedFormat<I>
    where
        I: Iterator<Item = B> + Clone,
        B: Borrow<Item<'f>>;
}

impl JiffStrftime for civil::Date {
    fn format_localized_with_items<'f, I, B>(&self, items: I, locale: Locale) -> DelayedFormat<I>
    where
        I: Iterator<Item = B> + Clone,
        B: Borrow<Item<'f>>,
    {
        DelayedFormat { date: Some(*self), time: None, off: None, items, locale }
    }
}

impl JiffStrftime for civil::Time {
    fn format_localized_with_items<'f, I, B>(&self, items: I, locale: Locale) -> DelayedFormat<I>
    where
        I: Iterator<Item = B> + Clone,
        B: Borrow<Item<'f>>,
    {
        DelayedFormat { date: None, time: Some(*self), off: None, items, locale }
    }
}

impl JiffStrftime for civil::DateTime {
    fn format_localized_with_items<'f, I, B>(&self, items: I, locale: Locale) -> DelayedFormat<I>
    where
        I: Iterator<Item = B> + Clone,
        B: Borrow<Item<'f>>,
    {
        DelayedFormat { date: Some(self.date()), time: Some(self.time()), off: None, items, locale }
    }
}

impl JiffStrftime for Timestamp {
    fn format_localized_with_items<'f, I, B>(&self, items: I, locale: Locale) -> DelayedFormat<I>
    where
        I: Iterator<Item = B> + Clone,
        B: Borrow<Item<'f>>,
    {
        let datetime = Offset::UTC.to_datetime(*self);
        DelayedFormat {
            date: Some(datetime.date()),
            time: Some(datetime.time()),
            off: Some((TimeZone::UTC, Offset::UTC)),
            items,
            locale,
        }
    }
}

impl JiffStrftime for ZonedDateTime {
    fn format_localized_with_items<'f, I, B>(&self, items: I, locale: Locale) -> DelayedFormat<I>
    where
        I: Iterator<Item = B> + Clone,
        B: Borrow<Item<'f>>,
    {
        DelayedFormat {
            date: Some(self.date()),
            time: Some(self.time()),
            off: Some((self.time_zone().clone(), self.offset())),
            items,
            locale,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;
    use core::fmt::{self, Write};
    use jiff::{
        civil::{date, time},
        tz,
    };

    use crate::Fixed;

    #[test]
    fn constructs_for_each_jiff_type() {
        let date = date(2024, 2, 9);
        let time = time(6, 54, 32, 0);
        let datetime = date.to_datetime(time);
        let timestamp = Timestamp::UNIX_EPOCH;
        let zoned = timestamp.to_zoned_datetime(tz::offset(-9).to_time_zone());

        let delayed = date.format("%F");
        assert_eq!(delayed.date, Some(date));
        assert_eq!(delayed.time, None);
        assert!(delayed.off.is_none());

        let delayed = time.format("%T");
        assert_eq!(delayed.date, None);
        assert_eq!(delayed.time, Some(time));
        assert!(delayed.off.is_none());

        let delayed = datetime.format("%F %T");
        assert_eq!(delayed.date, Some(date));
        assert_eq!(delayed.time, Some(time));
        assert!(delayed.off.is_none());

        let delayed = timestamp.format("%s");
        assert_eq!(delayed.date, Some(jiff::civil::date(1970, 1, 1)));
        assert_eq!(delayed.time, Some(jiff::civil::time(0, 0, 0, 0)));
        let (zone, offset) = delayed.off.as_ref().unwrap();
        assert_eq!(*offset, Offset::UTC);
        assert_eq!(zone.to_offset(timestamp), Offset::UTC);
        let datetime = delayed.date.unwrap().to_datetime(delayed.time.unwrap());
        assert_eq!(offset.to_timestamp(datetime).unwrap(), timestamp);

        let delayed = zoned.format("%z");
        assert_eq!(delayed.date, Some(jiff::civil::date(1969, 12, 31)));
        assert_eq!(delayed.time, Some(jiff::civil::time(15, 0, 0, 0)));
        let (zone, offset) = delayed.off.as_ref().unwrap();
        assert_eq!(*offset, tz::offset(-9));
        assert_eq!(zone.to_offset(timestamp), tz::offset(-9));
        let datetime = delayed.date.unwrap().to_datetime(delayed.time.unwrap());
        assert_eq!(offset.to_timestamp(datetime).unwrap(), timestamp);
    }

    #[test]
    fn civil_datetime_boundaries_do_not_require_a_timezone() {
        for datetime in [civil::DateTime::MIN, civil::DateTime::MAX] {
            let delayed = datetime.format("%F %T");
            assert_eq!(delayed.date, Some(datetime.date()));
            assert_eq!(delayed.time, Some(datetime.time()));
            assert!(delayed.off.is_none());
        }
    }

    #[test]
    fn timestamp_before_epoch_preserves_fractional_second() {
        let timestamp = Timestamp::new(0, -500_000_000).unwrap();
        let delayed = timestamp.format("%s");
        assert_eq!(delayed.date, Some(date(1969, 12, 31)));
        assert_eq!(delayed.time, Some(time(23, 59, 59, 500_000_000)));
        let datetime = delayed.date.unwrap().to_datetime(delayed.time.unwrap());
        assert_eq!(delayed.off.as_ref().unwrap().1.to_timestamp(datetime).unwrap(), timestamp);
    }

    #[test]
    fn timestamp_boundaries_round_trip_through_utc_fields() {
        for timestamp in [Timestamp::MIN, Timestamp::MAX] {
            let delayed = timestamp.format("%s");
            let datetime = delayed.date.unwrap().to_datetime(delayed.time.unwrap());
            assert_eq!(delayed.off.as_ref().map(|(_, offset)| *offset), Some(Offset::UTC));
            assert_eq!(Offset::UTC.to_timestamp(datetime).unwrap(), timestamp);
        }
    }

    #[test]
    fn retains_items_and_localization() {
        let date = date(2024, 2, 9);
        let delayed = date.format_localized("%x", Locale::de_DE);
        assert_eq!(delayed.locale, Locale::de_DE);
        assert!(delayed.items.clone().eq(StrftimeItems::new("%d.%m.%Y")));

        let items = StrftimeItems::new("%F").parse_to_owned().unwrap();
        let delayed = date.format_with_items(items.iter());
        assert_eq!(delayed.locale, Locale::POSIX);
        assert!(delayed.items.clone().eq(items.iter()));
    }

    #[test]
    fn formats_jiff_offset_range_without_truncating_hours() {
        let datetime = date(2024, 2, 9).at(6, 7, 8, 0);
        for (offset, expected) in [
            (Offset::MAX, "+2559 +25:59 +25:59:59 +25"),
            (Offset::MIN, "-2559 -25:59 -25:59:59 -25"),
        ] {
            let delayed = DelayedFormat::new_with_offset(
                Some(datetime.date()),
                Some(datetime.time()),
                &offset,
                StrftimeItems::new("%z %:z %::z %:::z"),
            );
            assert_eq!(delayed.to_string(), expected);
        }
    }

    #[test]
    fn constructors_and_offset_items_support_partial_values() {
        let date = date(2024, 2, 9);
        assert_eq!(
            DelayedFormat::new(Some(date), None, StrftimeItems::new("%F")).to_string(),
            "2024-02-09"
        );
        assert_eq!(
            DelayedFormat::new_with_locale(
                Some(date),
                None,
                StrftimeItems::new("%B"),
                Locale::fr_FR,
            )
            .to_string(),
            "février"
        );
        let items = [
            Item::Fixed(Fixed::TimezoneName),
            Item::Space(" "),
            Item::Fixed(Fixed::TimezoneOffsetZ),
            Item::Space(" "),
            Item::Fixed(Fixed::TimezoneOffsetColonZ),
        ];
        let delayed = DelayedFormat::new_with_offset_and_locale(
            None,
            None,
            &Offset::UTC,
            items.iter(),
            Locale::de_DE,
        );
        assert_eq!(delayed.to_string(), "UTC Z Z");
    }

    #[test]
    fn timezone_name_is_abbreviation_at_the_instant() {
        let zone = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
        let winter = date(2024, 1, 15).at(12, 0, 0, 0).to_zoned_datetime(zone.clone()).unwrap();
        let summer = date(2024, 7, 15).at(12, 0, 0, 0).to_zoned_datetime(zone).unwrap();
        assert_eq!(winter.format("%Z %z").to_string(), "EST -0500");
        assert_eq!(summer.format("%Z %z").to_string(), "EDT -0400");
        assert_eq!(Timestamp::UNIX_EPOCH.format("%Z").to_string(), "UTC");
        let fixed = tz::offset(-9).to_time_zone();
        let abbreviation = fixed.to_offset_info(Timestamp::UNIX_EPOCH);
        assert_eq!(
            Timestamp::UNIX_EPOCH.to_zoned_datetime(fixed.clone()).format("%Z").to_string(),
            abbreviation.abbreviation()
        );
    }

    #[test]
    fn timezone_name_and_offset_distinguish_repeated_local_times() {
        let zone = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
        let first = Offset::UTC
            .to_timestamp(date(2024, 11, 3).at(5, 30, 0, 0))
            .unwrap()
            .to_zoned_datetime(zone.clone());
        let second = Offset::UTC
            .to_timestamp(date(2024, 11, 3).at(6, 30, 0, 0))
            .unwrap()
            .to_zoned_datetime(zone);
        assert_eq!(
            first.format("%F %T %Z %z %s").to_string(),
            "2024-11-03 01:30:00 EDT -0400 1730611800"
        );
        assert_eq!(
            second.format("%F %T %Z %z %s").to_string(),
            "2024-11-03 01:30:00 EST -0500 1730615400"
        );
    }

    #[test]
    fn owned_items_render_and_display_padding_works() {
        let datetime = date(2024, 2, 9).at(6, 7, 8, 123_000_000);
        let items = StrftimeItems::new("date: %F").parse_to_owned().unwrap();
        assert_eq!(datetime.format_with_items(items.iter()).to_string(), "date: 2024-02-09");
        assert_eq!(format!("{:>14}", datetime.date().format("%F")), "    2024-02-09");
    }

    #[test]
    fn missing_fields_invalid_items_and_writer_failures_are_errors() {
        let mut output = String::new();
        assert!(date(2024, 2, 9).format("%T").write_to(&mut output).is_err());
        assert!(time(6, 7, 8, 0).format("%F").write_to(&mut output).is_err());
        assert!(date(2024, 2, 9).at(6, 7, 8, 0).format("%z").write_to(&mut output).is_err());
        assert!(date(2024, 2, 9).format("%Q").write_to(&mut output).is_err());
        assert!(Timestamp::UNIX_EPOCH.format("%#z").write_to(&mut output).is_err());
        let rfc = [Item::Fixed(Fixed::RFC2822)];
        let negative_year = date(-1, 1, 1).at(0, 0, 0, 0).to_zoned_datetime(TimeZone::UTC).unwrap();
        assert!(negative_year.format_with_items(rfc.iter()).write_to(&mut output).is_err());

        struct FailingWriter;
        impl Write for FailingWriter {
            fn write_str(&mut self, _: &str) -> fmt::Result {
                Err(fmt::Error)
            }
        }
        assert!(date(2024, 2, 9).format("%F").write_to(&mut FailingWriter).is_err());
    }

    #[test]
    fn timestamp_seconds_cover_negative_fractions_and_boundaries() {
        let timestamp = Timestamp::new(0, -500_000_000).unwrap();
        assert_eq!(timestamp.format("%s %.f").to_string(), "-1 .500");
        for timestamp in [Timestamp::MIN, Timestamp::MAX] {
            let expected = timestamp.as_second() - i64::from(timestamp.subsec_nanosecond() < 0);
            assert_eq!(timestamp.format("%s").to_string(), expected.to_string());
        }
    }
}
