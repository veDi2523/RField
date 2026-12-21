use std::io::Cursor;

use calamine::{open_workbook_auto_from_rs, Data, Reader};

use crate::models::{clean_id_string, normalize_sub_division, normalize_whitespace, NewConsumer};

#[derive(Debug, Default)]
struct ColumnMap {
    meter_no: Option<usize>,
    consumer_no: Option<usize>,
    consumer_name: Option<usize>,
    consumer_address: Option<usize>,
    sub_division: Option<usize>,
    mobile_no: Option<usize>,
    mi_lat: Option<usize>,
    mi_long: Option<usize>,
}

impl ColumnMap {
    fn from_headers<I, S>(headers: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut map = ColumnMap::default();
        for (idx, raw) in headers.into_iter().enumerate() {
            let key = normalize_whitespace(raw.as_ref()).to_ascii_lowercase();
            match key.as_str() {
                "meter no" | "meter_no" | "meterno" => map.meter_no = Some(idx),
                "consumer no" | "consumer_no" | "consumerno" => map.consumer_no = Some(idx),
                "consumer name" | "consumer_name" | "consumername" => {
                    map.consumer_name = Some(idx)
                }
                "consumer address" | "consumer_address" | "address" => {
                    map.consumer_address = Some(idx)
                }
                "sub-division" | "sub division" | "sub_division" | "subdivision" => {
                    map.sub_division = Some(idx)
                }
                "mobile no" | "mobile_no" | "mobileno" | "mobile" => map.mobile_no = Some(idx),
                "mi lat" | "mi_lat" | "lat" | "latitude" => map.mi_lat = Some(idx),
                "mi long" | "mi_long" | "long" | "lng" | "longitude" => map.mi_long = Some(idx),
                _ => {}
            }
        }

        let missing: Vec<&str> = [
            ("Meter No", map.meter_no.is_none()),
            ("Consumer No", map.consumer_no.is_none()),
            ("Consumer Name", map.consumer_name.is_none()),
            ("Consumer Address", map.consumer_address.is_none()),
            ("Sub-Division", map.sub_division.is_none()),
            ("Mobile No", map.mobile_no.is_none()),
            ("MI LAT", map.mi_lat.is_none()),
            ("MI LONG", map.mi_long.is_none()),
        ]
        .into_iter()
        .filter_map(|(name, is_missing)| if is_missing { Some(name) } else { None })
        .collect();

        if !missing.is_empty() {
            return Err(format!(
                "Missing required column(s): {}. Expected headers: Meter No, Consumer No, Consumer Name, Consumer Address, Sub-Division, Mobile No, MI LAT, MI LONG.",
                missing.join(", ")
            ));
        }

        Ok(map)
    }
}

fn data_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.is_finite() && f.fract() == 0.0 {
                format!("{:.0}", f)
            } else {
                f.to_string()
            }
        }
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(_) => String::new(),
    }
}

fn data_to_opt_f64(cell: &Data) -> Option<f64> {
    match cell {
        Data::Float(f) => f.is_finite().then_some(*f),
        Data::Int(i) => Some(*i as f64),
        Data::String(s) => s.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        _ => None,
    }
}

fn parse_opt_f64_str(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn parse_file_bytes(filename: &str, bytes: &[u8]) -> Result<Vec<NewConsumer>, String> {
    let lower = filename.trim().to_ascii_lowercase();
    if lower.ends_with(".csv") {
        parse_csv_bytes(bytes)
    } else if lower.ends_with(".xlsx") || lower.ends_with(".xls") {
        parse_excel_bytes(bytes)
    } else {
        Err("Unsupported file type. Please upload a .xlsx, .xls, or .csv file.".to_string())
    }
}

fn parse_csv_bytes(bytes: &[u8]) -> Result<Vec<NewConsumer>, String> {
    // Strip UTF-8 BOM if present
    let content = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);

    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(Cursor::new(content));

    let headers = reader
        .headers()
        .map_err(|e| format!("Failed to read CSV headers: {e}"))?
        .clone();

    let col = ColumnMap::from_headers(headers.iter())?;
    let mut rows = Vec::new();

    for result in reader.records() {
        let record = result.map_err(|e| format!("Failed to parse CSV row: {e}"))?;
        let get = |idx: Option<usize>| -> &str { idx.and_then(|i| record.get(i)).unwrap_or("") };

        let meter_no = clean_id_string(get(col.meter_no));
        let consumer_no = clean_id_string(get(col.consumer_no));
        let consumer_name = normalize_whitespace(get(col.consumer_name));
        let consumer_address = normalize_whitespace(get(col.consumer_address));
        let sub_division = normalize_sub_division(get(col.sub_division));
        let mobile_no = clean_id_string(get(col.mobile_no));
        let mi_lat = parse_opt_f64_str(get(col.mi_lat));
        let mi_long = parse_opt_f64_str(get(col.mi_long));

        if meter_no.is_empty()
            && consumer_no.is_empty()
            && consumer_name.is_empty()
            && sub_division.is_empty()
        {
            continue;
        }

        rows.push(NewConsumer {
            meter_no,
            consumer_no,
            consumer_name,
            consumer_address,
            sub_division,
            mobile_no,
            mi_lat,
            mi_long,
        });
    }

    Ok(rows)
}

fn parse_excel_bytes(bytes: &[u8]) -> Result<Vec<NewConsumer>, String> {
    let cursor = Cursor::new(bytes.to_vec());
    let mut workbook = open_workbook_auto_from_rs(cursor)
        .map_err(|e| format!("Failed to open Excel workbook: {e}"))?;

    let first_sheet = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| "The Excel workbook contains no sheets.".to_string())?;

    let range = workbook
        .worksheet_range(&first_sheet)
        .map_err(|e| format!("Failed to read worksheet '{first_sheet}': {e}"))?;

    let mut row_iter = range.rows();
    let header_row = row_iter
        .next()
        .ok_or_else(|| "The selected worksheet is empty.".to_string())?;

    let headers: Vec<String> = header_row.iter().map(data_to_string).collect();
    let col = ColumnMap::from_headers(headers.iter().map(|s| s.as_str()))?;

    let mut rows = Vec::new();
    for row in row_iter {
        let get_str = |idx: Option<usize>| -> String {
            idx.and_then(|i| row.get(i))
                .map(data_to_string)
                .unwrap_or_default()
        };
        let get_f64 =
            |idx: Option<usize>| -> Option<f64> { idx.and_then(|i| row.get(i)).and_then(data_to_opt_f64) };

        let meter_no = clean_id_string(&get_str(col.meter_no));
        let consumer_no = clean_id_string(&get_str(col.consumer_no));
        let consumer_name = normalize_whitespace(&get_str(col.consumer_name));
        let consumer_address = normalize_whitespace(&get_str(col.consumer_address));
        let sub_division = normalize_sub_division(&get_str(col.sub_division));
        let mobile_no = clean_id_string(&get_str(col.mobile_no));
        let mi_lat = get_f64(col.mi_lat);
        let mi_long = get_f64(col.mi_long);

        if meter_no.is_empty()
            && consumer_no.is_empty()
            && consumer_name.is_empty()
            && sub_division.is_empty()
        {
            continue;
        }

        rows.push(NewConsumer {
            meter_no,
            consumer_no,
            consumer_name,
            consumer_address,
            sub_division,
            mobile_no,
            mi_lat,
            mi_long,
        });
    }

    Ok(rows)
}
