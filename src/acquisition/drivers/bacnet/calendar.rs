/*
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
//! Conversion des dates et des calendriers entre BACnet et le modèle local.

use crate::statescheduler::{exceptions::EffectivePeriod, holidays::HolidayEntry};
use chrono::{Datelike, NaiveDate};
use rustbac_client::ClientDataValue as Value;
use rustbac_core::types::{DataValue, Date};

pub(super) fn values(value: &Value) -> &[Value] {
    match value {
        Value::Constructed { tag_num: 3, values } => values,
        Value::Null => &[],
        single => std::slice::from_ref(single),
    }
}

pub(super) fn tagged(tag_num: u8, data: impl Into<Vec<u8>>) -> Value {
    Value::ContextTagged {
        tag_num,
        data: data.into(),
    }
}

pub(super) fn group(tag_num: u8, values: Vec<Value>) -> Value {
    Value::Constructed { tag_num, values }
}

/// Emprunte les octets déjà validés pendant l'encodage du paquet.
pub(super) fn wire_value(value: &Value) -> Result<DataValue<'_>, String> {
    Ok(match value {
        Value::Null => DataValue::Null,
        Value::Date(date) => DataValue::Date(*date),
        Value::Time(time) => DataValue::Time(*time),
        Value::Signed(state) => DataValue::Signed(*state),
        Value::Unsigned(state) => DataValue::Unsigned(*state),
        Value::Enumerated(state) => DataValue::Enumerated(*state),
        Value::Boolean(state) => DataValue::Boolean(*state),
        Value::ContextTagged { tag_num, data } => DataValue::ContextTagged {
            tag_num: *tag_num,
            data,
        },
        Value::Constructed { tag_num, values } => DataValue::Constructed {
            tag_num: *tag_num,
            values: values.iter().map(wire_value).collect::<Result<_, _>>()?,
        },
        _ => return Err("Valeur non prise en charge pour un transfert de planning BACnet.".into()),
    })
}

pub(super) fn concrete_date(date: Date) -> Result<NaiveDate, String> {
    let year = decode_year(date.year_since_1900).ok_or("Date BACnet sans année.")?;
    NaiveDate::from_ymd_opt(year, date.month.into(), date.day.into())
        .ok_or_else(|| "Date BACnet invalide.".into())
}

fn decode_year(year: u8) -> Option<i32> {
    (year != 255).then_some(1900 + i32::from(year))
}

fn encode_year(year: Option<i32>) -> Result<u8, String> {
    match year {
        None => Ok(255),
        Some(year) if (1900..=2154).contains(&year) => Ok((year - 1900) as u8),
        _ => Err("Une année BACnet doit être comprise entre 1900 et 2154.".into()),
    }
}

fn encode_date(date: Option<NaiveDate>) -> Result<Date, String> {
    match date {
        None => Ok(Date {
            year_since_1900: 255,
            month: 255,
            day: 255,
            weekday: 255,
        }),
        Some(date) => Ok(Date {
            year_since_1900: encode_year(Some(date.year()))?,
            month: date.month() as u8,
            day: date.day() as u8,
            weekday: date.weekday().number_from_monday() as u8,
        }),
    }
}

pub(super) fn decode_range(values: &[Value]) -> Result<EffectivePeriod, String> {
    let [Value::Date(start), Value::Date(end)] = values else {
        return Err("Période BACnet invalide : deux dates sont attendues.".into());
    };
    let bound = |date: Date| {
        if date.year_since_1900 == 255 && date.month == 255 && date.day == 255 {
            Ok(None)
        } else {
            concrete_date(date).map(Some)
        }
    };
    let period = EffectivePeriod {
        start: bound(*start)?,
        end: bound(*end)?,
    };
    period.validate()?;
    Ok(period)
}

pub(super) fn encode_range(period: EffectivePeriod) -> Result<Vec<Value>, String> {
    period.validate()?;
    Ok(vec![
        Value::Date(encode_date(period.start)?),
        Value::Date(encode_date(period.end)?),
    ])
}

pub(super) fn decode_entry(value: &Value) -> Result<HolidayEntry, String> {
    match value {
        Value::ContextTagged { tag_num: 0, data } => {
            let &[year, month, day, weekday] = data.as_slice() else {
                return Err("Date du Calendar BACnet invalide.".into());
            };
            date_pattern(decode_year(year), month, day, weekday)?;
            Ok(HolidayEntry::DatePattern {
                year: decode_year(year),
                month,
                day,
                weekday,
            })
        }
        Value::Constructed { tag_num: 1, values } => {
            let period = decode_range(values)?;
            Ok(HolidayEntry::DateRange {
                start: period.start,
                end: period.end,
            })
        }
        Value::ContextTagged { tag_num: 2, data } => {
            let &[month, week, weekday] = data.as_slice() else {
                return Err("Motif de semaine du Calendar BACnet invalide.".into());
            };
            week_pattern(month, week, weekday)?;
            Ok(HolidayEntry::MonthWeek {
                month,
                week,
                weekday,
            })
        }
        _ => Err("Type de date du Calendar BACnet inconnu.".into()),
    }
}

fn date_pattern(year: Option<i32>, month: u8, day: u8, weekday: u8) -> Result<Value, String> {
    if !matches!(month, 1..=14 | 255)
        || !matches!(day, 1..=34 | 255)
        || !matches!(weekday, 1..=7 | 255)
    {
        return Err("Motif de date BACnet invalide.".into());
    }
    Ok(tagged(0, [encode_year(year)?, month, day, weekday]))
}

fn week_pattern(month: u8, week: u8, weekday: u8) -> Result<Value, String> {
    if !matches!(month, 1..=14 | 255)
        || !matches!(week, 1..=9 | 255)
        || !matches!(weekday, 1..=7 | 255)
    {
        return Err("Motif de semaine BACnet invalide.".into());
    }
    Ok(tagged(2, [month, week, weekday]))
}

pub(super) fn encode_entry(entry: &HolidayEntry) -> Result<Value, String> {
    let octet =
        |n: u32| u8::try_from(n).map_err(|_| "Composante de calendrier hors limites.".to_string());
    match *entry {
        HolidayEntry::FixedDate { date } => date_pattern(
            Some(date.year()),
            date.month() as u8,
            date.day() as u8,
            date.weekday().number_from_monday() as u8,
        ),
        HolidayEntry::Annual { month, day } => date_pattern(None, octet(month)?, octet(day)?, 255),
        HolidayEntry::Weekly { weekday } if weekday < 7 => {
            week_pattern(255, 255, weekday as u8 + 1)
        }
        HolidayEntry::NthWeekday {
            nth,
            weekday,
            month,
        } if matches!(nth, -1 | 1..=5) && weekday < 7 => week_pattern(
            octet(month.unwrap_or(255))?,
            if nth == -1 { 6 } else { nth as u8 },
            weekday as u8 + 1,
        ),
        HolidayEntry::DateRange { start, end } => {
            Ok(group(1, encode_range(EffectivePeriod { start, end })?))
        }
        HolidayEntry::MonthWeek {
            month,
            week,
            weekday,
        } => week_pattern(month, week, weekday),
        HolidayEntry::DatePattern {
            year,
            month,
            day,
            weekday,
        } => date_pattern(year, month, day, weekday),
        _ => Err("Récurrence locale incompatible avec un Calendar BACnet.".into()),
    }
}
