//! Delayed formatting and formatting helpers.

use alloc::string::String;
use core::borrow::Borrow;
use core::fmt::{self, Write};

use jiff::{
    Timestamp, civil,
    tz::{Offset, TimeZone},
};

use super::locales::{am_pm, decimal_point, default_locale, long_months, long_weekdays};
use super::locales::{short_months, short_weekdays};
use super::{
    Colons, Fixed, InternalFixed, InternalInternal, Item, Locale, Numeric, OffsetFormat,
    OffsetPrecision, Pad,
};

/// The available Jiff date and time fields and format items.
///
/// Civil values only provide their own fields. Timestamps are represented in
/// UTC, while zoned datetimes retain their local fields, offset, and time zone.
///
/// `%Z` uses the Jiff time zone's abbreviation at the represented instant
/// (including the offset-derived abbreviation of a fixed time zone).
/// Civil datetimes without an offset are treated as UTC for `%s`. Numeric
/// offsets support Jiff's full range; those beyond 23:59 are not RFC offsets.
#[derive(Debug)]
pub struct DelayedFormat<I> {
    /// The date view, if any.
    pub(super) date: Option<civil::Date>,
    /// The time view, if any.
    pub(super) time: Option<civil::Time>,
    /// The Timezone and local-to-UTC difference for the offset (timezone), if any.
    pub(super) off: Option<(TimeZone, Offset)>,
    pub(super) items: I,
    pub(super) locale: Locale,
}

impl<'a, I: Iterator<Item = B> + Clone, B: Borrow<Item<'a>>> DelayedFormat<I> {
    /// Creates a formatter from optional civil date and time fields.
    #[must_use]
    pub fn new(date: Option<civil::Date>, time: Option<civil::Time>, items: I) -> Self {
        Self::new_with_locale(date, time, items, default_locale())
    }

    /// Creates a formatter with an additional fixed UTC offset.
    #[must_use]
    pub fn new_with_offset(
        date: Option<civil::Date>,
        time: Option<civil::Time>,
        offset: &Offset,
        items: I,
    ) -> Self {
        Self::new_with_offset_and_locale(date, time, offset, items, default_locale())
    }

    /// Creates a formatter with a locale.
    #[must_use]
    pub fn new_with_locale(
        date: Option<civil::Date>,
        time: Option<civil::Time>,
        items: I,
        locale: Locale,
    ) -> Self {
        Self { date, time, off: None, items, locale }
    }

    /// Creates a formatter with a fixed UTC offset and locale.
    #[must_use]
    pub fn new_with_offset_and_locale(
        date: Option<civil::Date>,
        time: Option<civil::Time>,
        offset: &Offset,
        items: I,
        locale: Locale,
    ) -> Self {
        Self { date, time, off: Some((offset.to_time_zone(), *offset)), items, locale }
    }

    /// Writes the formatted items to a writer.
    ///
    /// # Errors
    ///
    /// Returns an error if an item is invalid, requires unavailable fields,
    /// or the writer fails.
    pub fn write_to(&self, w: &mut (impl Write + ?Sized)) -> fmt::Result {
        for item in self.items.clone() {
            match *item.borrow() {
                Item::Literal(s) | Item::Space(s) => w.write_str(s),
                Item::OwnedLiteral(ref s) | Item::OwnedSpace(ref s) => w.write_str(s),
                Item::Numeric(ref spec, pad) => self.format_numeric(w, spec, pad),
                Item::Fixed(ref spec) => self.format_fixed(w, spec),
                Item::Error => Err(fmt::Error),
            }?;
        }
        Ok(())
    }

    fn format_numeric(
        &self,
        w: &mut (impl Write + ?Sized),
        spec: &Numeric,
        pad: Pad,
    ) -> fmt::Result {
        use self::Numeric::*;

        fn write_one(w: &mut (impl Write + ?Sized), v: u8) -> fmt::Result {
            w.write_char((b'0' + v) as char)
        }

        fn write_two(w: &mut (impl Write + ?Sized), v: u8, pad: Pad) -> fmt::Result {
            let ones = b'0' + v % 10;
            match (v / 10, pad) {
                (0, Pad::None) => {}
                (0, Pad::Space) => w.write_char(' ')?,
                (tens, _) => w.write_char((b'0' + tens) as char)?,
            }
            w.write_char(ones as char)
        }

        #[inline]
        fn write_year(w: &mut (impl Write + ?Sized), year: i16, pad: Pad) -> fmt::Result {
            if (1000..=9999).contains(&year) {
                // fast path
                write_hundreds(w, (year / 100) as u8)?;
                write_hundreds(w, (year % 100) as u8)
            } else {
                write_n(w, 4, year as i64, pad, !(0..10_000).contains(&year))
            }
        }

        fn write_n(
            w: &mut (impl Write + ?Sized),
            n: usize,
            v: i64,
            pad: Pad,
            always_sign: bool,
        ) -> fmt::Result {
            if always_sign {
                match pad {
                    Pad::None => write!(w, "{v:+}"),
                    Pad::Zero => write!(w, "{:+01$}", v, n + 1),
                    Pad::Space => write!(w, "{:+1$}", v, n + 1),
                }
            } else {
                match pad {
                    Pad::None => write!(w, "{v}"),
                    Pad::Zero => write!(w, "{v:0n$}"),
                    Pad::Space => write!(w, "{v:n$}"),
                }
            }
        }

        match (spec, self.date, self.time) {
            (Year, Some(d), _) => write_year(w, d.year(), pad),
            (YearDiv100, Some(d), _) => write_two(w, d.year().div_euclid(100) as u8, pad),
            (YearMod100, Some(d), _) => write_two(w, d.year().rem_euclid(100) as u8, pad),
            (IsoYear, Some(d), _) => write_year(w, d.iso_week_date().year(), pad),
            (IsoYearDiv100, Some(d), _) => {
                write_two(w, d.iso_week_date().year().div_euclid(100) as u8, pad)
            }
            (IsoYearMod100, Some(d), _) => {
                write_two(w, d.iso_week_date().year().rem_euclid(100) as u8, pad)
            }
            (Quarter, Some(d), _) => write_one(w, ((d.month() - 1) / 3 + 1) as u8),
            (Month, Some(d), _) => write_two(w, d.month() as u8, pad),
            (Day, Some(d), _) => write_two(w, d.day() as u8, pad),
            (WeekFromSun, Some(d), _) => write_two(
                w,
                ((d.day_of_year() - i16::from(d.weekday().to_sunday_zero_offset()) + 6) / 7) as u8,
                pad,
            ),
            (WeekFromMon, Some(d), _) => write_two(
                w,
                ((d.day_of_year() - i16::from(d.weekday().to_monday_zero_offset()) + 6) / 7) as u8,
                pad,
            ),
            (IsoWeek, Some(d), _) => write_two(w, d.iso_week_date().week() as u8, pad),
            (NumDaysFromSun, Some(d), _) => write_one(w, d.weekday().to_sunday_zero_offset() as u8),
            (WeekdayFromMon, Some(d), _) => write_one(w, d.weekday().to_monday_one_offset() as u8),
            (Ordinal, Some(d), _) => write_n(w, 3, i64::from(d.day_of_year()), pad, false),
            (Hour, _, Some(t)) => write_two(w, t.hour() as u8, pad),
            (Hour12, _, Some(t)) => write_two(w, ((t.hour() + 11) % 12 + 1) as u8, pad),
            (Minute, _, Some(t)) => write_two(w, t.minute() as u8, pad),
            (Second, _, Some(t)) => write_two(w, t.second() as u8, pad),
            (Nanosecond, _, Some(t)) => write_n(w, 9, t.subsec_nanosecond() as i64, pad, false),
            (Timestamp, Some(d), Some(t)) => {
                let days = d.duration_since(civil::date(1970, 1, 1)).as_secs();
                let seconds = days
                    + i64::from(t.hour()) * 3600
                    + i64::from(t.minute()) * 60
                    + i64::from(t.second())
                    - i64::from(self.off.as_ref().map_or(0, |(_, offset)| offset.seconds()));
                write_n(w, 9, seconds, pad, false)
            }
            (Internal(_), _, _) => Ok(()), // for future expansion
            _ => Err(fmt::Error),          // insufficient arguments for given format
        }
    }

    fn format_fixed(&self, w: &mut (impl Write + ?Sized), spec: &Fixed) -> fmt::Result {
        use Fixed::*;
        use InternalInternal::*;

        fn write_fraction(w: &mut (impl Write + ?Sized), nano: i32, decimal: &str) -> fmt::Result {
            if nano == 0 {
                return Ok(());
            }
            w.write_str(decimal)?;
            if nano % 1_000_000 == 0 {
                write!(w, "{:03}", nano / 1_000_000)
            } else if nano % 1_000 == 0 {
                write!(w, "{:06}", nano / 1_000)
            } else {
                write!(w, "{nano:09}")
            }
        }

        match (spec, self.date, self.time, self.off.as_ref()) {
            (ShortMonthName, Some(d), _, _) => {
                w.write_str(short_months(self.locale)[(d.month() - 1) as usize])
            }
            (LongMonthName, Some(d), _, _) => {
                w.write_str(long_months(self.locale)[(d.month() - 1) as usize])
            }
            (ShortWeekdayName, Some(d), _, _) => w.write_str(
                short_weekdays(self.locale)[d.weekday().to_sunday_zero_offset() as usize],
            ),
            (LongWeekdayName, Some(d), _, _) => w.write_str(
                long_weekdays(self.locale)[d.weekday().to_sunday_zero_offset() as usize],
            ),
            (LowerAmPm, _, Some(t), _) => {
                for c in am_pm(self.locale)[usize::from(t.hour() >= 12)]
                    .chars()
                    .flat_map(char::to_lowercase)
                {
                    w.write_char(c)?;
                }
                Ok(())
            }
            (UpperAmPm, _, Some(t), _) => {
                w.write_str(am_pm(self.locale)[usize::from(t.hour() >= 12)])
            }
            (Nanosecond, _, Some(t), _) => {
                write_fraction(w, t.subsec_nanosecond(), decimal_point(self.locale))
            }
            (Nanosecond3, _, Some(t), _) => {
                write!(w, "{}{:03}", decimal_point(self.locale), t.subsec_nanosecond() / 1_000_000)
            }
            (Nanosecond6, _, Some(t), _) => {
                write!(w, "{}{:06}", decimal_point(self.locale), t.subsec_nanosecond() / 1_000)
            }
            (Nanosecond9, _, Some(t), _) => {
                write!(w, "{}{:09}", decimal_point(self.locale), t.subsec_nanosecond())
            }
            (Internal(InternalFixed { val: Digits3 }), _, Some(t), _) => {
                write!(w, "{:03}", t.subsec_nanosecond() / 1_000_000)
            }
            (Internal(InternalFixed { val: Digits6 }), _, Some(t), _) => {
                write!(w, "{:06}", t.subsec_nanosecond() / 1_000)
            }
            (Internal(InternalFixed { val: Digits9 }), _, Some(t), _) => {
                write!(w, "{:09}", t.subsec_nanosecond())
            }
            (TimezoneName, date, time, Some((zone, offset))) => {
                let timestamp = if zone.to_fixed_offset().is_ok() {
                    Timestamp::UNIX_EPOCH
                } else {
                    let datetime = date.ok_or(fmt::Error)?.to_datetime(time.ok_or(fmt::Error)?);
                    offset.to_timestamp(datetime).map_err(|_| fmt::Error)?
                };
                w.write_str(zone.to_offset_info(timestamp).abbreviation())
            }
            (TimezoneOffset | TimezoneOffsetZ, _, _, Some((_, off))) => format_offset(
                w,
                *off,
                OffsetPrecision::Minutes,
                Colons::Maybe,
                *spec == TimezoneOffsetZ,
            ),
            (TimezoneOffsetColon | TimezoneOffsetColonZ, _, _, Some((_, off))) => format_offset(
                w,
                *off,
                OffsetPrecision::Minutes,
                Colons::Colon,
                *spec == TimezoneOffsetColonZ,
            ),
            (TimezoneOffsetDoubleColon, _, _, Some((_, off))) => {
                format_offset(w, *off, OffsetPrecision::Seconds, Colons::Colon, false)
            }
            (TimezoneOffsetTripleColon, _, _, Some((_, off))) => {
                format_offset(w, *off, OffsetPrecision::Hours, Colons::None, false)
            }
            (RFC2822, Some(d), Some(t), Some((_, off))) => {
                if !(0..=9999).contains(&d.year()) {
                    return Err(fmt::Error);
                }
                let english = default_locale();
                write!(
                    w,
                    "{}, {} {} {:04} {:02}:{:02}:{:02} ",
                    short_weekdays(english)[d.weekday().to_sunday_zero_offset() as usize],
                    d.day(),
                    short_months(english)[(d.month() - 1) as usize],
                    d.year(),
                    t.hour(),
                    t.minute(),
                    t.second(),
                )?;
                format_offset(w, *off, OffsetPrecision::Minutes, Colons::None, false)
            }
            (RFC3339, Some(d), Some(t), Some((_, off))) => {
                self.format_numeric(w, &Numeric::Year, Pad::Zero)?;
                write!(
                    w,
                    "-{:02}-{:02}T{:02}:{:02}:{:02}",
                    d.month(),
                    d.day(),
                    t.hour(),
                    t.minute(),
                    t.second()
                )?;
                write_fraction(w, t.subsec_nanosecond(), ".")?;
                format_offset(w, *off, OffsetPrecision::Minutes, Colons::Colon, false)
            }
            _ => Err(fmt::Error),
        }
    }
}

impl<'a, I: Iterator<Item = B> + Clone, B: Borrow<Item<'a>>> fmt::Display for DelayedFormat<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut result = String::new();
        self.write_to(&mut result)?;
        f.pad(&result)
    }
}

fn format_offset(
    w: &mut (impl Write + ?Sized),
    offset: Offset,
    precision: OffsetPrecision,
    colons: Colons,
    allow_zulu: bool,
) -> fmt::Result {
    let seconds = offset.seconds();
    let max_minutes = if seconds.abs() < 24 * 3600 { 24 * 60 - 1 } else { 26 * 60 - 1 };
    OffsetFormat { precision, colons, allow_zulu, padding: Pad::Zero }.format(
        w,
        seconds,
        max_minutes,
    )
}

impl OffsetFormat {
    fn format(&self, w: &mut (impl Write + ?Sized), off: i32, max_minutes: i32) -> fmt::Result {
        if self.allow_zulu && off == 0 {
            return w.write_char('Z');
        }
        let (sign, off) = if off < 0 { ('-', -off) } else { ('+', off) };
        let hours;
        let mut mins = 0;
        let mut secs = 0;
        let precision = match self.precision {
            OffsetPrecision::Hours => {
                hours = (off / 3600) as u8;
                OffsetPrecision::Hours
            }
            OffsetPrecision::Minutes | OffsetPrecision::OptionalMinutes => {
                let minutes = ((off + 30) / 60).min(max_minutes);
                mins = (minutes % 60) as u8;
                hours = (minutes / 60) as u8;
                if self.precision == OffsetPrecision::OptionalMinutes && mins == 0 {
                    OffsetPrecision::Hours
                } else {
                    OffsetPrecision::Minutes
                }
            }
            OffsetPrecision::Seconds
            | OffsetPrecision::OptionalSeconds
            | OffsetPrecision::OptionalMinutesAndSeconds => {
                let minutes = off / 60;
                secs = (off % 60) as u8;
                mins = (minutes % 60) as u8;
                hours = (minutes / 60) as u8;
                if self.precision != OffsetPrecision::Seconds && secs == 0 {
                    if self.precision == OffsetPrecision::OptionalMinutesAndSeconds && mins == 0 {
                        OffsetPrecision::Hours
                    } else {
                        OffsetPrecision::Minutes
                    }
                } else {
                    OffsetPrecision::Seconds
                }
            }
        };
        let colons = self.colons == Colons::Colon;

        if hours < 10 {
            if self.padding == Pad::Space {
                w.write_char(' ')?;
            }
            w.write_char(sign)?;
            if self.padding == Pad::Zero {
                w.write_char('0')?;
            }
            w.write_char((b'0' + hours) as char)?;
        } else {
            w.write_char(sign)?;
            write_hundreds(w, hours)?;
        }
        if let OffsetPrecision::Minutes | OffsetPrecision::Seconds = precision {
            if colons {
                w.write_char(':')?;
            }
            write_hundreds(w, mins)?;
        }
        if let OffsetPrecision::Seconds = precision {
            if colons {
                w.write_char(':')?;
            }
            write_hundreds(w, secs)?;
        }
        Ok(())
    }
}

/// Equivalent to `{:02}` formatting for n < 100.
fn write_hundreds(w: &mut (impl Write + ?Sized), n: u8) -> fmt::Result {
    if n >= 100 {
        return Err(fmt::Error);
    }
    w.write_char((b'0' + n / 10) as char)?;
    w.write_char((b'0' + n % 10) as char)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{JiffStrftime, StrftimeItems};
    use jiff::civil::{date, time};

    #[test]
    fn test_delayed_write_to() {
        let dt = Timestamp::new(1_643_723_400, 123_456_789).unwrap();
        let df = dt.format("%Y-%m-%d %H:%M:%S%.9f");
        let mut output = String::new();
        df.write_to(&mut output).unwrap();
        assert_eq!(output, "2022-02-01 13:50:00.123456789");
    }

    #[test]
    fn test_with_locale_delayed_write_to() {
        let dt = Timestamp::new(1_643_723_400, 123_456_789).unwrap();
        let df = dt.format_localized("%A, %B %d, %Y", Locale::ja_JP);
        let mut output = String::new();
        df.write_to(&mut output).unwrap();
        assert_eq!(output, "火曜日, 2月 01, 2022");
    }

    #[test]
    fn test_date_format() {
        let d = date(2012, 3, 4);
        assert_eq!(d.format("%Y,%C,%y,%G,%g").to_string(), "2012,20,12,2012,12");
        assert_eq!(d.format("%m,%b,%h,%B").to_string(), "03,Mar,Mar,March");
        assert_eq!(d.format("%q").to_string(), "1");
        assert_eq!(d.format("%d,%e").to_string(), "04, 4");
        assert_eq!(d.format("%U,%W,%V").to_string(), "10,09,09");
        assert_eq!(d.format("%a,%A,%w,%u").to_string(), "Sun,Sunday,0,7");
        assert_eq!(d.format("%j").to_string(), "064"); // since 2012 is a leap year
        assert_eq!(d.format("%D,%x").to_string(), "03/04/12,03/04/12");
        assert_eq!(d.format("%F").to_string(), "2012-03-04");
        assert_eq!(d.format("%v").to_string(), " 4-Mar-2012");
        assert_eq!(d.format("%t%n%%%n%t").to_string(), "\t\n%\n\t");

        // non-four-digit years
        assert_eq!(date(1234, 1, 1).format("%Y").to_string(), "1234");
        assert_eq!(date(123, 1, 1).format("%Y").to_string(), "0123");
        assert_eq!(date(12, 1, 1).format("%Y").to_string(), "0012");
        assert_eq!(date(1, 1, 1).format("%Y").to_string(), "0001");
        assert_eq!(date(0, 1, 1).format("%Y").to_string(), "0000");
        assert_eq!(date(-1, 1, 1).format("%Y").to_string(), "-0001");
        assert_eq!(date(-12, 1, 1).format("%Y").to_string(), "-0012");
        assert_eq!(date(-123, 1, 1).format("%Y").to_string(), "-0123");
        assert_eq!(date(-1234, 1, 1).format("%Y").to_string(), "-1234");

        // corner cases
        assert_eq!(date(2007, 12, 31).format("%G,%g,%U,%W,%V").to_string(), "2008,08,52,53,01");
        assert_eq!(date(2010, 1, 3).format("%G,%g,%U,%W,%V").to_string(), "2009,09,01,00,53");
    }

    #[test]
    fn test_time_format() {
        let t = time(3, 5, 7, 98_765_432);
        assert_eq!(t.format("%H,%k,%I,%l,%P,%p").to_string(), "03, 3,03, 3,am,AM");
        assert_eq!(t.format("%M").to_string(), "05");
        assert_eq!(t.format("%S,%f,%.f").to_string(), "07,098765432,.098765432");
        assert_eq!(t.format("%.3f,%.6f,%.9f").to_string(), ".098,.098765,.098765432");
        assert_eq!(t.format("%R").to_string(), "03:05");
        assert_eq!(t.format("%T,%X").to_string(), "03:05:07,03:05:07");
        assert_eq!(t.format("%r").to_string(), "03:05:07 AM");
        assert_eq!(t.format("%t%n%%%n%t").to_string(), "\t\n%\n\t");

        let t = time(3, 5, 7, 432_100_000);
        assert_eq!(t.format("%S,%f,%.f").to_string(), "07,432100000,.432100");
        assert_eq!(t.format("%.3f,%.6f,%.9f").to_string(), ".432,.432100,.432100000");

        let t = time(3, 5, 7, 210_000_000);
        assert_eq!(t.format("%S,%f,%.f").to_string(), "07,210000000,.210");
        assert_eq!(t.format("%.3f,%.6f,%.9f").to_string(), ".210,.210000,.210000000");

        let t = time(3, 5, 7, 0);
        assert_eq!(t.format("%S,%f,%.f").to_string(), "07,000000000,");
        assert_eq!(t.format("%.3f,%.6f,%.9f").to_string(), ".000,.000000,.000000000");

        // corner cases
        assert_eq!(time(13, 57, 9, 0).format("%r").to_string(), "01:57:09 PM");
    }

    #[test]
    fn test_datetime_format() {
        let dt = date(2010, 9, 8).at(7, 6, 54, 321_000_000);
        assert_eq!(dt.format("%c").to_string(), "Wed Sep  8 07:06:54 2010");
        assert_eq!(dt.format("%s").to_string(), "1283929614");
        assert_eq!(dt.format("%t%n%%%n%t").to_string(), "\t\n%\n\t");
    }

    #[test]
    fn test_datetime_format_alignment() {
        let datetime =
            Offset::UTC.to_timestamp(date(2007, 1, 2).at(12, 34, 56, 123_456_789)).unwrap();
        // Item::Literal, odd number of padding bytes.
        let percent = datetime.format("%%");
        assert_eq!(format!("{percent:>4}"), "   %");
        assert_eq!(format!("{percent:<4}"), "%   ");
        assert_eq!(format!("{percent:^4}"), " %  ");

        // Item::Numeric, custom non-ASCII padding character
        let year = datetime.format("%Y");
        assert_eq!(format!("{year:—>6}"), "——2007");
        assert_eq!(format!("{year:—<6}"), "2007——");
        assert_eq!(format!("{year:—^6}"), "—2007—");

        // Item::Fixed
        let tz = datetime.format("%Z");
        assert_eq!(format!("{tz:>5}"), "  UTC");
        assert_eq!(format!("{tz:<5}"), "UTC  ");
        assert_eq!(format!("{tz:^5}"), " UTC ");

        // [Item::Numeric, Item::Space, Item::Literal, Item::Space, Item::Numeric]
        let ymd = datetime.format("%Y %B %d");
        assert_eq!(format!("{ymd:>17}"), "  2007 January 02");
        assert_eq!(format!("{ymd:<17}"), "2007 January 02  ");
        assert_eq!(format!("{ymd:^17}"), " 2007 January 02 ");

        // Truncated
        let time = datetime.format("%T%.6f");
        assert_eq!(format!("{time:.13}"), "12:34:56.1234");
    }

    #[test]
    fn test_offset_formatting() {
        fn check_all(precision: OffsetPrecision, expected: [[&str; 7]; 12]) {
            fn check(
                precision: OffsetPrecision,
                colons: Colons,
                padding: Pad,
                allow_zulu: bool,
                offsets: [Offset; 7],
                expected: [&str; 7],
            ) {
                let offset_format = OffsetFormat { precision, colons, allow_zulu, padding };
                for (offset, expected) in offsets.iter().zip(expected.iter()) {
                    let mut output = String::new();
                    offset_format.format(&mut output, offset.seconds(), 24 * 60 - 1).unwrap();
                    assert_eq!(&output, expected);
                }
            }
            // +03:45, -03:30, +11:00, -11:00:22, +02:34:26, -12:34:30, +00:00
            let offsets = [
                Offset::from_seconds(13_500).unwrap(),
                Offset::from_seconds(-12_600).unwrap(),
                Offset::from_seconds(39_600).unwrap(),
                Offset::from_seconds(-39_622).unwrap(),
                Offset::from_seconds(9266).unwrap(),
                Offset::from_seconds(-45270).unwrap(),
                Offset::from_seconds(0).unwrap(),
            ];
            check(precision, Colons::Colon, Pad::Zero, false, offsets, expected[0]);
            check(precision, Colons::Colon, Pad::Zero, true, offsets, expected[1]);
            check(precision, Colons::Colon, Pad::Space, false, offsets, expected[2]);
            check(precision, Colons::Colon, Pad::Space, true, offsets, expected[3]);
            check(precision, Colons::Colon, Pad::None, false, offsets, expected[4]);
            check(precision, Colons::Colon, Pad::None, true, offsets, expected[5]);
            check(precision, Colons::None, Pad::Zero, false, offsets, expected[6]);
            check(precision, Colons::None, Pad::Zero, true, offsets, expected[7]);
            check(precision, Colons::None, Pad::Space, false, offsets, expected[8]);
            check(precision, Colons::None, Pad::Space, true, offsets, expected[9]);
            check(precision, Colons::None, Pad::None, false, offsets, expected[10]);
            check(precision, Colons::None, Pad::None, true, offsets, expected[11]);
            // `Colons::Maybe` should format the same as `Colons::None`
            check(precision, Colons::Maybe, Pad::Zero, false, offsets, expected[6]);
            check(precision, Colons::Maybe, Pad::Zero, true, offsets, expected[7]);
            check(precision, Colons::Maybe, Pad::Space, false, offsets, expected[8]);
            check(precision, Colons::Maybe, Pad::Space, true, offsets, expected[9]);
            check(precision, Colons::Maybe, Pad::None, false, offsets, expected[10]);
            check(precision, Colons::Maybe, Pad::None, true, offsets, expected[11]);
        }
        check_all(
            OffsetPrecision::Hours,
            [
                ["+03", "-03", "+11", "-11", "+02", "-12", "+00"],
                ["+03", "-03", "+11", "-11", "+02", "-12", "Z"],
                [" +3", " -3", "+11", "-11", " +2", "-12", " +0"],
                [" +3", " -3", "+11", "-11", " +2", "-12", "Z"],
                ["+3", "-3", "+11", "-11", "+2", "-12", "+0"],
                ["+3", "-3", "+11", "-11", "+2", "-12", "Z"],
                ["+03", "-03", "+11", "-11", "+02", "-12", "+00"],
                ["+03", "-03", "+11", "-11", "+02", "-12", "Z"],
                [" +3", " -3", "+11", "-11", " +2", "-12", " +0"],
                [" +3", " -3", "+11", "-11", " +2", "-12", "Z"],
                ["+3", "-3", "+11", "-11", "+2", "-12", "+0"],
                ["+3", "-3", "+11", "-11", "+2", "-12", "Z"],
            ],
        );
        check_all(
            OffsetPrecision::Minutes,
            [
                ["+03:45", "-03:30", "+11:00", "-11:00", "+02:34", "-12:35", "+00:00"],
                ["+03:45", "-03:30", "+11:00", "-11:00", "+02:34", "-12:35", "Z"],
                [" +3:45", " -3:30", "+11:00", "-11:00", " +2:34", "-12:35", " +0:00"],
                [" +3:45", " -3:30", "+11:00", "-11:00", " +2:34", "-12:35", "Z"],
                ["+3:45", "-3:30", "+11:00", "-11:00", "+2:34", "-12:35", "+0:00"],
                ["+3:45", "-3:30", "+11:00", "-11:00", "+2:34", "-12:35", "Z"],
                ["+0345", "-0330", "+1100", "-1100", "+0234", "-1235", "+0000"],
                ["+0345", "-0330", "+1100", "-1100", "+0234", "-1235", "Z"],
                [" +345", " -330", "+1100", "-1100", " +234", "-1235", " +000"],
                [" +345", " -330", "+1100", "-1100", " +234", "-1235", "Z"],
                ["+345", "-330", "+1100", "-1100", "+234", "-1235", "+000"],
                ["+345", "-330", "+1100", "-1100", "+234", "-1235", "Z"],
            ],
        );
        #[rustfmt::skip]
        check_all(
            OffsetPrecision::Seconds,
            [
                ["+03:45:00", "-03:30:00", "+11:00:00", "-11:00:22", "+02:34:26", "-12:34:30", "+00:00:00"],
                ["+03:45:00", "-03:30:00", "+11:00:00", "-11:00:22", "+02:34:26", "-12:34:30", "Z"],
                [" +3:45:00", " -3:30:00", "+11:00:00", "-11:00:22", " +2:34:26", "-12:34:30", " +0:00:00"],
                [" +3:45:00", " -3:30:00", "+11:00:00", "-11:00:22", " +2:34:26", "-12:34:30", "Z"],
                ["+3:45:00", "-3:30:00", "+11:00:00", "-11:00:22", "+2:34:26", "-12:34:30", "+0:00:00"],
                ["+3:45:00", "-3:30:00", "+11:00:00", "-11:00:22", "+2:34:26", "-12:34:30", "Z"],
                ["+034500", "-033000", "+110000", "-110022", "+023426", "-123430", "+000000"],
                ["+034500", "-033000", "+110000", "-110022", "+023426", "-123430", "Z"],
                [" +34500", " -33000", "+110000", "-110022", " +23426", "-123430", " +00000"],
                [" +34500", " -33000", "+110000", "-110022", " +23426", "-123430", "Z"],
                ["+34500", "-33000", "+110000", "-110022", "+23426", "-123430", "+00000"],
                ["+34500", "-33000", "+110000", "-110022", "+23426", "-123430", "Z"],
            ],
        );
        check_all(
            OffsetPrecision::OptionalMinutes,
            [
                ["+03:45", "-03:30", "+11", "-11", "+02:34", "-12:35", "+00"],
                ["+03:45", "-03:30", "+11", "-11", "+02:34", "-12:35", "Z"],
                [" +3:45", " -3:30", "+11", "-11", " +2:34", "-12:35", " +0"],
                [" +3:45", " -3:30", "+11", "-11", " +2:34", "-12:35", "Z"],
                ["+3:45", "-3:30", "+11", "-11", "+2:34", "-12:35", "+0"],
                ["+3:45", "-3:30", "+11", "-11", "+2:34", "-12:35", "Z"],
                ["+0345", "-0330", "+11", "-11", "+0234", "-1235", "+00"],
                ["+0345", "-0330", "+11", "-11", "+0234", "-1235", "Z"],
                [" +345", " -330", "+11", "-11", " +234", "-1235", " +0"],
                [" +345", " -330", "+11", "-11", " +234", "-1235", "Z"],
                ["+345", "-330", "+11", "-11", "+234", "-1235", "+0"],
                ["+345", "-330", "+11", "-11", "+234", "-1235", "Z"],
            ],
        );
        check_all(
            OffsetPrecision::OptionalSeconds,
            [
                ["+03:45", "-03:30", "+11:00", "-11:00:22", "+02:34:26", "-12:34:30", "+00:00"],
                ["+03:45", "-03:30", "+11:00", "-11:00:22", "+02:34:26", "-12:34:30", "Z"],
                [" +3:45", " -3:30", "+11:00", "-11:00:22", " +2:34:26", "-12:34:30", " +0:00"],
                [" +3:45", " -3:30", "+11:00", "-11:00:22", " +2:34:26", "-12:34:30", "Z"],
                ["+3:45", "-3:30", "+11:00", "-11:00:22", "+2:34:26", "-12:34:30", "+0:00"],
                ["+3:45", "-3:30", "+11:00", "-11:00:22", "+2:34:26", "-12:34:30", "Z"],
                ["+0345", "-0330", "+1100", "-110022", "+023426", "-123430", "+0000"],
                ["+0345", "-0330", "+1100", "-110022", "+023426", "-123430", "Z"],
                [" +345", " -330", "+1100", "-110022", " +23426", "-123430", " +000"],
                [" +345", " -330", "+1100", "-110022", " +23426", "-123430", "Z"],
                ["+345", "-330", "+1100", "-110022", "+23426", "-123430", "+000"],
                ["+345", "-330", "+1100", "-110022", "+23426", "-123430", "Z"],
            ],
        );
        check_all(
            OffsetPrecision::OptionalMinutesAndSeconds,
            [
                ["+03:45", "-03:30", "+11", "-11:00:22", "+02:34:26", "-12:34:30", "+00"],
                ["+03:45", "-03:30", "+11", "-11:00:22", "+02:34:26", "-12:34:30", "Z"],
                [" +3:45", " -3:30", "+11", "-11:00:22", " +2:34:26", "-12:34:30", " +0"],
                [" +3:45", " -3:30", "+11", "-11:00:22", " +2:34:26", "-12:34:30", "Z"],
                ["+3:45", "-3:30", "+11", "-11:00:22", "+2:34:26", "-12:34:30", "+0"],
                ["+3:45", "-3:30", "+11", "-11:00:22", "+2:34:26", "-12:34:30", "Z"],
                ["+0345", "-0330", "+11", "-110022", "+023426", "-123430", "+00"],
                ["+0345", "-0330", "+11", "-110022", "+023426", "-123430", "Z"],
                [" +345", " -330", "+11", "-110022", " +23426", "-123430", " +0"],
                [" +345", " -330", "+11", "-110022", " +23426", "-123430", "Z"],
                ["+345", "-330", "+11", "-110022", "+23426", "-123430", "+0"],
                ["+345", "-330", "+11", "-110022", "+23426", "-123430", "Z"],
            ],
        );
    }

    #[test]
    fn test_offset_minute_rounding_no_24h_rollover() {
        for (secs, colons, expected) in [
            (86_399, Colons::Colon, "+23:59"),
            (86_399, Colons::None, "+2359"),
            (86_370, Colons::Colon, "+23:59"),
            (-86_399, Colons::Colon, "-23:59"),
            (-86_370, Colons::None, "-2359"),
            (86_369, Colons::Colon, "+23:59"),
            (86_400, Colons::Colon, "+24:00"),
            (93_599, Colons::Colon, "+25:59"),
            (-93_599, Colons::Colon, "-25:59"),
        ] {
            let offset = Offset::from_seconds(secs).unwrap();
            let mut output = String::new();
            format_offset(&mut output, offset, OffsetPrecision::Minutes, colons, false).unwrap();
            assert_eq!(output, expected, "offset {secs}s formatted incorrectly");
        }

        let offset = Offset::from_seconds(86_399).unwrap();
        let datetime = date(2020, 1, 1).at(0, 0, 0, 0);
        let delayed = DelayedFormat::new_with_offset(
            Some(datetime.date()),
            Some(datetime.time()),
            &offset,
            StrftimeItems::new("%+"),
        );
        assert_eq!(delayed.to_string(), "2020-01-01T00:00:00+23:59");
    }

    #[test]
    fn rfc_formats_support_wide_jiff_offsets() {
        let datetime = date(2024, 2, 9).at(6, 7, 8, 0);
        let delayed = DelayedFormat::new_with_offset(
            Some(datetime.date()),
            Some(datetime.time()),
            &Offset::MAX,
            StrftimeItems::new("%+"),
        );
        assert_eq!(delayed.to_string(), "2024-02-09T06:07:08+25:59");
        let items = [Item::Fixed(Fixed::RFC2822)];
        let delayed = DelayedFormat::new_with_offset(
            Some(datetime.date()),
            Some(datetime.time()),
            &Offset::MIN,
            items.iter(),
        );
        assert_eq!(delayed.to_string(), "Fri, 9 Feb 2024 06:07:08 -2559");
    }
}
