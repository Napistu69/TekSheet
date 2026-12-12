//! The function catalog behind formula autocomplete. Names and categories come straight from
//! the IronCalc engine (see functions_gen.rs); signatures and one-line help for the most-used
//! functions are written here in our own words.
use serde::Serialize;

#[path = "functions_gen.rs"]
mod generated;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct FunctionInfo {
    pub name: String,
    pub category: String,
    pub signature: String,
    pub description: String,
}

const HELP: &[(&str, &str, &str)] = &[
    ("SUM", "SUM(number1, [number2], ...)", "Adds numbers and ranges."),
    ("AVERAGE", "AVERAGE(number1, [number2], ...)", "Arithmetic mean of the numbers."),
    ("COUNT", "COUNT(value1, [value2], ...)", "Counts cells that hold numbers."),
    ("COUNTA", "COUNTA(value1, [value2], ...)", "Counts cells that are not empty."),
    ("COUNTBLANK", "COUNTBLANK(range)", "Counts empty cells in a range."),
    ("MIN", "MIN(number1, [number2], ...)", "Smallest number."),
    ("MAX", "MAX(number1, [number2], ...)", "Largest number."),
    ("IF", "IF(test, value_if_true, [value_if_false])", "Picks one of two results depending on a test."),
    ("IFS", "IFS(test1, value1, [test2, value2], ...)", "Returns the value of the first test that is TRUE."),
    ("IFERROR", "IFERROR(value, value_if_error)", "Returns a fallback when the value is any error."),
    ("IFNA", "IFNA(value, value_if_na)", "Returns a fallback only for #N/A."),
    ("AND", "AND(test1, [test2], ...)", "TRUE when every test is TRUE."),
    ("OR", "OR(test1, [test2], ...)", "TRUE when at least one test is TRUE."),
    ("NOT", "NOT(test)", "Flips TRUE and FALSE."),
    ("XOR", "XOR(test1, [test2], ...)", "TRUE when an odd number of tests are TRUE."),
    ("SWITCH", "SWITCH(expression, value1, result1, [default])", "Matches a value against a list and returns the paired result."),
    ("LET", "LET(name1, value1, [name2, value2, ...], calculation)", "Names intermediate results inside one formula."),
    ("LAMBDA", "LAMBDA([param1, ...], calculation)", "Builds a reusable custom function."),
    ("MAP", "MAP(array1, [array2, ...], lambda)", "Applies a LAMBDA to every element."),
    ("REDUCE", "REDUCE(initial, array, lambda)", "Folds an array into one value with a LAMBDA."),
    ("SCAN", "SCAN(initial, array, lambda)", "Like REDUCE but returns every intermediate value."),
    ("BYROW", "BYROW(array, lambda)", "Applies a LAMBDA to each row."),
    ("BYCOL", "BYCOL(array, lambda)", "Applies a LAMBDA to each column."),
    ("SUMIF", "SUMIF(range, criteria, [sum_range])", "Adds the cells that meet one condition."),
    ("SUMIFS", "SUMIFS(sum_range, criteria_range1, criteria1, ...)", "Adds the cells that meet every condition."),
    ("COUNTIF", "COUNTIF(range, criteria)", "Counts cells that meet one condition."),
    ("COUNTIFS", "COUNTIFS(criteria_range1, criteria1, ...)", "Counts rows that meet every condition."),
    ("AVERAGEIF", "AVERAGEIF(range, criteria, [average_range])", "Mean of the cells that meet one condition."),
    ("AVERAGEIFS", "AVERAGEIFS(average_range, criteria_range1, criteria1, ...)", "Mean of the cells that meet every condition."),
    ("MAXIFS", "MAXIFS(max_range, criteria_range1, criteria1, ...)", "Largest value among rows that meet the conditions."),
    ("MINIFS", "MINIFS(min_range, criteria_range1, criteria1, ...)", "Smallest value among rows that meet the conditions."),
    ("SUMPRODUCT", "SUMPRODUCT(array1, [array2], ...)", "Multiplies matching elements and adds the products."),
    ("XLOOKUP", "XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])", "Finds a value and returns the matching item from another range."),
    ("XMATCH", "XMATCH(lookup_value, lookup_array, [match_mode], [search_mode])", "Position of a value in a range."),
    ("VLOOKUP", "VLOOKUP(lookup_value, table, column_index, [approximate])", "Looks down the first column and returns a value from the same row."),
    ("HLOOKUP", "HLOOKUP(lookup_value, table, row_index, [approximate])", "Looks along the first row and returns a value from the same column."),
    ("LOOKUP", "LOOKUP(lookup_value, lookup_vector, [result_vector])", "Classic one-row or one-column lookup."),
    ("INDEX", "INDEX(array, row, [column])", "Value at a given row and column of a range."),
    ("MATCH", "MATCH(lookup_value, lookup_array, [match_type])", "Position of a value in a row or column."),
    ("CHOOSE", "CHOOSE(index, value1, [value2], ...)", "Picks a value by its position in the list."),
    ("OFFSET", "OFFSET(reference, rows, cols, [height], [width])", "A range shifted from a starting reference."),
    ("INDIRECT", "INDIRECT(ref_text, [a1])", "Turns text like \"B3\" into a reference."),
    ("ROW", "ROW([reference])", "Row number of a reference."),
    ("COLUMN", "COLUMN([reference])", "Column number of a reference."),
    ("ROWS", "ROWS(array)", "Number of rows in a range."),
    ("COLUMNS", "COLUMNS(array)", "Number of columns in a range."),
    ("TRANSPOSE", "TRANSPOSE(array)", "Swaps rows and columns."),
    ("FILTER", "FILTER(array, include, [if_empty])", "Keeps the rows where include is TRUE (spills)."),
    ("SORT", "SORT(array, [sort_index], [sort_order], [by_col])", "Sorted copy of a range (spills)."),
    ("SORTBY", "SORTBY(array, by_array1, [order1], ...)", "Sorts a range by other ranges (spills)."),
    ("UNIQUE", "UNIQUE(array, [by_col], [exactly_once])", "Distinct values of a range (spills)."),
    ("SEQUENCE", "SEQUENCE(rows, [columns], [start], [step])", "A grid of sequential numbers (spills)."),
    ("TAKE", "TAKE(array, rows, [columns])", "First or last rows/columns of an array."),
    ("DROP", "DROP(array, rows, [columns])", "Array without its first or last rows/columns."),
    ("HSTACK", "HSTACK(array1, [array2], ...)", "Joins arrays side by side."),
    ("VSTACK", "VSTACK(array1, [array2], ...)", "Stacks arrays on top of each other."),
    ("CHOOSECOLS", "CHOOSECOLS(array, col1, [col2], ...)", "Picks columns from an array."),
    ("CHOOSEROWS", "CHOOSEROWS(array, row1, [row2], ...)", "Picks rows from an array."),
    ("TOCOL", "TOCOL(array, [ignore], [scan_by_column])", "Flattens an array into one column."),
    ("TOROW", "TOROW(array, [ignore], [scan_by_column])", "Flattens an array into one row."),
    ("ROUND", "ROUND(number, digits)", "Rounds to a number of digits."),
    ("ROUNDUP", "ROUNDUP(number, digits)", "Rounds away from zero."),
    ("ROUNDDOWN", "ROUNDDOWN(number, digits)", "Rounds toward zero."),
    ("INT", "INT(number)", "Rounds down to a whole number."),
    ("MOD", "MOD(number, divisor)", "Remainder after division."),
    ("ABS", "ABS(number)", "Distance from zero."),
    ("POWER", "POWER(number, power)", "Number raised to a power."),
    ("SQRT", "SQRT(number)", "Square root."),
    ("PRODUCT", "PRODUCT(number1, [number2], ...)", "Multiplies numbers."),
    ("RAND", "RAND()", "Random number from 0 to 1 (recalculates)."),
    ("RANDBETWEEN", "RANDBETWEEN(bottom, top)", "Random whole number in a range."),
    ("MEDIAN", "MEDIAN(number1, [number2], ...)", "Middle value."),
    ("MODE", "MODE(number1, [number2], ...)", "Most frequent value."),
    ("STDEV", "STDEV(number1, [number2], ...)", "Sample standard deviation."),
    ("STDEV.S", "STDEV.S(number1, [number2], ...)", "Sample standard deviation."),
    ("STDEV.P", "STDEV.P(number1, [number2], ...)", "Population standard deviation."),
    ("VAR.S", "VAR.S(number1, [number2], ...)", "Sample variance."),
    ("RANK", "RANK(number, ref, [order])", "Rank of a number in a list."),
    ("LARGE", "LARGE(array, k)", "k-th largest value."),
    ("SMALL", "SMALL(array, k)", "k-th smallest value."),
    ("PERCENTILE", "PERCENTILE(array, k)", "Value at a percentile."),
    ("SUBTOTAL", "SUBTOTAL(function_number, ref1, ...)", "SUM/AVERAGE/COUNT etc. that can skip hidden rows."),
    ("CONCAT", "CONCAT(text1, [text2], ...)", "Joins text."),
    ("CONCATENATE", "CONCATENATE(text1, [text2], ...)", "Joins text (older name)."),
    ("TEXTJOIN", "TEXTJOIN(delimiter, ignore_empty, text1, ...)", "Joins text with a separator."),
    ("TEXTSPLIT", "TEXTSPLIT(text, col_delimiter, [row_delimiter], ...)", "Splits text into cells (spills)."),
    ("LEFT", "LEFT(text, [count])", "First characters of text."),
    ("RIGHT", "RIGHT(text, [count])", "Last characters of text."),
    ("MID", "MID(text, start, count)", "Characters from the middle of text."),
    ("LEN", "LEN(text)", "Number of characters."),
    ("FIND", "FIND(find_text, within_text, [start])", "Position of text (case-sensitive)."),
    ("SEARCH", "SEARCH(find_text, within_text, [start])", "Position of text (ignores case, allows wildcards)."),
    ("SUBSTITUTE", "SUBSTITUTE(text, old, new, [instance])", "Replaces matching text."),
    ("REPLACE", "REPLACE(text, start, count, new_text)", "Replaces characters by position."),
    ("TRIM", "TRIM(text)", "Removes extra spaces."),
    ("UPPER", "UPPER(text)", "Capital letters."),
    ("LOWER", "LOWER(text)", "Small letters."),
    ("PROPER", "PROPER(text)", "Capitalises each word."),
    ("TEXT", "TEXT(value, format_code)", "Formats a number as text, e.g. TEXT(A1, \"0.00\")."),
    ("VALUE", "VALUE(text)", "Turns text that looks like a number into a number."),
    ("REGEXEXTRACT", "REGEXEXTRACT(text, pattern, [mode], [case])", "Pulls out the part of text matching a pattern."),
    ("REGEXTEST", "REGEXTEST(text, pattern, [case])", "TRUE when text matches a pattern."),
    ("REGEXREPLACE", "REGEXREPLACE(text, pattern, replacement, ...)", "Replaces text matching a pattern."),
    ("TODAY", "TODAY()", "Today's date."),
    ("NOW", "NOW()", "Current date and time."),
    ("DATE", "DATE(year, month, day)", "Builds a date."),
    ("TIME", "TIME(hour, minute, second)", "Builds a time."),
    ("YEAR", "YEAR(date)", "Year of a date."),
    ("MONTH", "MONTH(date)", "Month of a date (1-12)."),
    ("DAY", "DAY(date)", "Day of the month."),
    ("WEEKDAY", "WEEKDAY(date, [type])", "Day of the week as a number."),
    ("EDATE", "EDATE(start_date, months)", "Date a number of months away."),
    ("EOMONTH", "EOMONTH(start_date, months)", "Last day of a month."),
    ("DATEDIF", "DATEDIF(start, end, unit)", "Difference between dates in years, months or days."),
    ("NETWORKDAYS", "NETWORKDAYS(start, end, [holidays])", "Working days between two dates."),
    ("WORKDAY", "WORKDAY(start, days, [holidays])", "Date a number of working days away."),
    ("PMT", "PMT(rate, periods, present_value, [future_value], [type])", "Payment per period for a loan."),
    ("FV", "FV(rate, periods, payment, [present_value], [type])", "Future value of an investment."),
    ("PV", "PV(rate, periods, payment, [future_value], [type])", "Present value of an investment."),
    ("NPV", "NPV(rate, value1, [value2], ...)", "Net present value of cash flows."),
    ("IRR", "IRR(values, [guess])", "Internal rate of return."),
    ("XIRR", "XIRR(values, dates, [guess])", "Rate of return for dated cash flows."),
    ("XNPV", "XNPV(rate, values, dates)", "Net present value for dated cash flows."),
    ("ISBLANK", "ISBLANK(value)", "TRUE when the cell is empty."),
    ("ISNUMBER", "ISNUMBER(value)", "TRUE for numbers."),
    ("ISTEXT", "ISTEXT(value)", "TRUE for text."),
    ("ISERROR", "ISERROR(value)", "TRUE for any error."),
    ("ISNA", "ISNA(value)", "TRUE for #N/A."),
    ("NA", "NA()", "Returns #N/A on purpose."),
];

fn tidy_category(c: &str) -> String {
    if c.starts_with("Engineering") {
        "Engineering".into()
    } else if c.starts_with("Compatibility") {
        "Compatibility".into()
    } else {
        c.into()
    }
}

/// Every engine function, sorted by name, with help where we have it.
pub fn catalog() -> Vec<FunctionInfo> {
    let mut v: Vec<FunctionInfo> = generated::engine_functions()
        .into_iter()
        .map(|(cat, name)| {
            let help = HELP.iter().find(|h| h.0 == name);
            let category = tidy_category(cat);
            FunctionInfo {
                signature: help.map(|h| h.1.to_string()).unwrap_or_else(|| format!("{name}(...)")),
                description: help.map(|h| h.2.to_string()).unwrap_or_else(|| format!("{category} function.")),
                name,
                category,
            }
        })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v.dedup_by(|a, b| a.name == b.name);
    v
}

/// Names in HELP that the engine does not have (should be empty; checked by tests).
pub fn help_without_engine() -> Vec<&'static str> {
    let names: std::collections::HashSet<String> = generated::engine_functions().into_iter().map(|(_, n)| n).collect();
    HELP.iter().map(|h| h.0).filter(|n| !names.contains(*n)).collect()
}
