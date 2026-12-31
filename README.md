# jiff-strftime

strftime localized formatting for Jiff dates and times.
The strftime formatting code is adapted from [Chrono](https://github.com/chronotope/chrono).

```rust
use jiff::civil::date;
use jiff_strftime::JiffStrftime as _;

assert_eq!(date(2024, 2, 9).format("%F").to_string(), "2024-02-09");
```

`JiffStrftime` supports civil dates, times and datetimes, timestamps, and zoned datetimes.
See the [`strftime` documentation](https://docs.rs/jiff-strftime/latest/jiff_strftime/strftime/)
for format specifiers. Localized formatting and reusable format items are also supported.

`%Z` prints Jiff's time zone abbreviation at the represented instant. `%s` treats civil
datetimes without an offset as UTC.

## Features

* `std` (default): implements `std::error::Error` for format-string errors.
* `core-error`: implements `core::error::Error` without this crate's `std` feature.
* `defmt`: enables `defmt` implementations for format items.

Allocation and localized formatting are always available. Jiff's default features, including
`std`, are enabled even when this crate's `std` feature is disabled.

The minimum supported Rust version is 1.85.

## License

This project is licensed under either of

* [Apache License, Version 2.0](https://www.apache.org/licenses/LICENSE-2.0)
* [MIT License](https://opensource.org/licenses/MIT)

at your option.
