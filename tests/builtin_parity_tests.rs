// Copyright (c) 2026 the Sarita project authors

//! Parity table for the built-in functions and value methods that Sarita Arena's guide documents. Every case is evaluated through the GRL parser and expression evaluator.
//! Expected values come from that guide's examples, hand calculation, or Python's `datetime`/`math`.

use sarita_stream::ast::action::ActionNode;
use sarita_stream::engine::evaluate_expr;
use sarita_stream::error::Result;
use sarita_stream::functions::is_builtin;
use sarita_stream::model::{DataContext, FactValue};
use sarita_stream::parser::parse_rules;

/// Evaluates one GRL expression in `ctx`.
fn eval(ctx: &mut DataContext, expr: &str) -> Result<FactValue> {
    let rules = parse_rules(&format!("rule T {{ when true then Out = {expr}; }}"))?;
    match rules.first().and_then(|r| r.then_scope.first()) {
        Some(ActionNode::Assign { value, .. }) => evaluate_expr(value, ctx),
        other => panic!("unexpected parse of {expr}: {other:?}"),
    }
}

fn context() -> DataContext {
    let mut ctx = DataContext::new();
    ctx.insert("Json", "{\"qty\": 4}");
    ctx.insert("Padded", "  a b \n\t");
    ctx.insert("Items", FactValue::Array(vec![1.into(), 2.into()]));
    ctx.insert(
        "Obj",
        FactValue::Object([("a".to_string(), FactValue::Integer(1))].into()),
    );
    // Arena replaces Now with virtual time starting at the epoch.
    ctx.register_function("Now", |_| Ok(FactValue::Date(0)));
    ctx
}

enum E {
    I(i64),
    R(f64),
    B(bool),
    S(&'static str),
    D(i64),
    Null,
}

fn matches(got: &FactValue, want: &E) -> bool {
    match (got, want) {
        (FactValue::Integer(a), E::I(b)) | (FactValue::Date(a), E::D(b)) => a == b,
        (FactValue::Real(a), E::R(b)) => (a - b).abs() <= 1e-12 * b.abs().max(1.0),
        (FactValue::Boolean(a), E::B(b)) => a == b,
        (FactValue::String(a), E::S(b)) => a == b,
        (FactValue::Null, E::Null) => true,
        _ => false,
    }
}

const NOV9: i64 = 1_794_182_400_000; // 2026-11-09T00:00:00Z
const NOV9_0830: i64 = 1_794_213_000_000; // 2026-11-09T08:30:00Z

#[rustfmt::skip]
const CASES: &[(&str, E)] = &[
    // 13.4 values and logic
    ("IsNil(nil)", E::B(true)), ("IsNil(1)", E::B(false)), ("Coalesce(Missing.qty, 1)", E::I(1)),
    ("IsZero(\"\")", E::B(true)), ("IsZero(0.5)", E::B(false)),
    ("NearlyEquals(0.1 + 0.2, 0.3)", E::B(true)), ("NearlyEquals(1, 1.1)", E::B(false)),
    ("ApproxEquals(1, 1.1, 0.2)", E::B(true)),
    ("Changed(\"x\")", E::B(true)), ("Forget(\"x\")", E::B(true)), ("Assert(1)", E::B(true)),
    ("AssertFact(1)", E::B(true)), ("RetractFact(\"x\")", E::B(true)),
    // 13.5 strings
    ("StringContains(\"sarita\", \"rit\")", E::B(true)), ("StringStartsWith(\"Sarita\", \"Sar\")", E::B(true)),
    ("StringEndsWith(\"Sarita\", \"ita\")", E::B(true)), ("StringLength(\"héllo\")", E::I(5)),
    ("ToUpper(\"abc\")", E::S("ABC")), ("ToLower(\"ABC\")", E::S("abc")), ("StringTrim(Padded)", E::S("a b")),
    ("StringReplace(\"a-b-c\", \"-\", \"+\")", E::S("a+b+c")), ("RegexMatch(\"order-42\", \"[0-9]+\")", E::B(true)),
    ("RegexFind(\"id=17;\", \"[0-9]+\")", E::S("17")), ("RegexFind(\"abc\", \"[0-9]+\")", E::Null),
    ("RegexReplace(\"2026-11-09\", \"([0-9]+)-([0-9]+)-([0-9]+)\", \"$3/$2/$1\")", E::S("09/11/2026")),
    // 13.6 methods
    ("\"  Sarita Arena  \".Trim().ToUpper()", E::S("SARITA ARENA")), ("\"héllo\".Len()", E::I(5)),
    ("\"ABC\".ToLower()", E::S("abc")), ("\"Sarita\".Contains(\"rit\")", E::B(true)),
    ("\"Sarita\".HasPrefix(\"Sar\")", E::B(true)), ("\"Sarita\".HasSuffix(\"ita\")", E::B(true)),
    ("\"banana\".Index(\"an\")", E::I(1)), ("\"banana\".LastIndex(\"an\")", E::I(3)), ("\"banana\".Index(\"x\")", E::I(-1)),
    ("\"banana\".Count(\"a\")", E::I(3)), ("\"a\".Compare(\"b\")", E::I(-1)), ("\"b\".Compare(\"b\")", E::I(0)),
    ("\"a-b\".Replace(\"-\", \"+\")", E::S("a+b")), ("\"ab\".Repeat(3)", E::S("ababab")),
    ("ToJSON(\"a,b,c\".Split(\",\"))", E::S("[\"a\",\"b\",\"c\"]")), ("\"order-42\".MatchString(\"^order\")", E::B(true)),
    ("\"b\".In(\"a\", \"b\")", E::B(true)), ("\"b\".In([\"a\", \"c\"])", E::B(false)),
    ("Items.Len()", E::I(2)), ("Items.Contains(2)", E::B(true)), ("Items.In(5, 2)", E::B(true)), ("Obj.Len()", E::I(1)),
    // 13.7 collections
    ("Count([3, 5, 8])", E::I(3)), ("Count({ \"a\": 1, \"b\": 2 })", E::I(2)), ("Count(nil)", E::I(0)),
    ("Sum([3, 5, 8])", E::I(16)), ("Sum([1, 2.5])", E::R(3.5)), ("Avg([3, 5, 8])", E::R(16.0 / 3.0)), ("Avg([])", E::R(0.0)),
    ("ArrayContains([1, 2], 2)", E::B(true)), ("Contains(\"abc\", \"b\")", E::B(true)), ("In(2, [1, 2])", E::B(true)),
    ("ContainsStr([\"a\", \"b\"], \"b\")", E::B(true)),
    // 13.8 JSON
    ("ToJSON(ParseJSON(Json))", E::S("{\"qty\":4}")),
    ("ToJSON(MergeJSON({ \"a\": 1, \"b\": 2 }, { \"b\": 3, \"c\": 4 }))", E::S("{\"a\":1,\"b\":3,\"c\":4}")),
    ("ToJSON({ \"z\": 1, \"a\": [true, \"x\"] })", E::S("{\"a\":[true,\"x\"],\"z\":1}")),
    // 13.9 dates (UTC)
    ("GetYear(Now())", E::I(1970)),
    ("DateFormat(DateParse(\"2026-11-09T08:30:00Z\"), \"yyyy-MM-dd HH:mm\")", E::S("2026-11-09 08:30")),
    ("DateFormat(DateAddDays(DateParse(\"2026-11-09T08:30:00Z\"), 1), \"yyyy-MM-dd\")", E::S("2026-11-10")),
    ("DateFormat(\"2026-11-09T08:30:00Z\", \"EEE d MMM yyyy h:mm a\")", E::S("Mon 9 Nov 2026 8:30 AM")),
    ("TimeFormat(\"2026-11-09T08:30:00Z\", \"HH:mm\")", E::S("08:30")),
    ("DateParse(\"2026-11-09 08:30\", \"yyyy-MM-dd HH:mm\")", E::D(NOV9_0830)),
    ("DateParse(\"2026-11-09T16:30:00+08:00\")", E::D(NOV9_0830)), ("DateParse(\"2026-11-09T08:30:00.250Z\")", E::D(NOV9_0830 + 250)),
    ("DateParse(\"2026/11/09 08:30:00\")", E::D(NOV9_0830)), ("DateParse(\"11/09/2026\")", E::D(NOV9)),
    ("MakeDate(2026, 11, 9)", E::D(NOV9)), ("MakeDateTime(2026, 11, 9, 8, 30, 0)", E::D(NOV9_0830)),
    ("MakeTime(2026, 11, 9, 8, 30, 0)", E::D(NOV9_0830)), ("MakeDate(2026, 13, 1)", E::D(1_798_761_600_000)),
    ("GetMonth(\"2026-11-09\")", E::I(11)), ("GetDay(\"2026-11-09\")", E::I(9)),
    ("GetHour(\"2026-11-09T08:30:15Z\")", E::I(8)), ("GetMinute(\"2026-11-09T08:30:15Z\")", E::I(30)),
    ("GetSecond(\"2026-11-09T08:30:15Z\")", E::I(15)), ("GetDayOfWeek(\"2026-11-09\")", E::I(2)),
    ("GetTimeYear(\"2026-11-09\")", E::I(2026)), ("GetTimeMonth(\"2026-11-09\")", E::I(11)),
    ("GetTimeDay(\"2026-11-09\")", E::I(9)), ("GetTimeHour(\"2026-11-09T08:30:15Z\")", E::I(8)),
    ("GetTimeMinute(\"2026-11-09T08:30:15Z\")", E::I(30)), ("GetTimeSecond(\"2026-11-09T08:30:15Z\")", E::I(15)),
    ("DateAddSeconds(0, 90)", E::D(90_000)), ("DateAddMinutes(0, 1.5)", E::D(90_000)), ("DateAddHours(0, 2)", E::D(7_200_000)),
    ("DateAddMonths(\"2024-01-31\", 1)", E::D(1_709_164_800_000)), ("DateAddYears(\"2024-02-29\", 1)", E::D(1_740_700_800_000)),
    ("DateSubtractSeconds(90, 30)", E::D(60_000)), ("DateSubtractMinutes(120, 1)", E::D(60_000)),
    ("DateSubtractHours(7200, 1)", E::D(3_600_000)), ("DateSubtractDays(\"2026-03-01\", 1)", E::D(1_772_236_800_000)),
    ("DateSubtractMonths(\"2026-03-31\", 1)", E::D(1_772_236_800_000)), ("DateSubtractYears(\"2028-02-29\", 4)", E::D(1_709_164_800_000)),
    ("DateDiffSeconds(\"2026-11-09T10:00:00Z\", \"2026-11-09T08:00:00Z\")", E::R(7200.0)),
    ("DateDiffMinutes(\"2026-11-09T10:00:00Z\", \"2026-11-09T08:00:00Z\")", E::R(120.0)),
    ("DateDiffHours(\"2026-11-09T10:00:00Z\", \"2026-11-09T08:00:00Z\")", E::R(2.0)),
    ("DateDiffDays(\"2026-11-10\", \"2026-11-09\")", E::R(1.0)),
    ("DurationSeconds(5)", E::R(5.0)), ("DurationMinutes(2)", E::R(120.0)), ("DurationHours(1)", E::R(3600.0)),
    ("DurationDays(1)", E::R(86400.0)), ("IsBefore(\"2026-01-01\", \"2026-01-02\")", E::B(true)),
    ("IsAfter(\"2026-01-01\", \"2026-01-02\")", E::B(false)), ("IsTimeBefore(1, 2)", E::B(true)), ("IsTimeAfter(1, 2)", E::B(false)),
    ("IsSameDay(\"2026-11-09T01:00:00Z\", \"2026-11-09T23:00:00Z\")", E::B(true)),
    ("IsBetweenDates(\"2026-11-09\", \"2026-11-01\", \"2026-11-09\")", E::B(true)),
    ("IsPast(\"2000-01-01\")", E::B(true)), ("IsFuture(\"2000-01-01\")", E::B(false)),
    // 13.10 maths
    ("Min(3, 9, 4)", E::I(3)), ("Max(3, 9, 4)", E::I(9)), ("Max(1, 2.5)", E::R(2.5)), ("Abs(-3)", E::I(3)), ("Abs(-2.5)", E::R(2.5)),
    ("Round(2.5)", E::R(3.0)), ("Round(-2.5)", E::R(-3.0)), ("Round(3)", E::I(3)), ("RoundToEven(2.5)", E::R(2.0)),
    ("Ceil(1.2)", E::R(2.0)), ("Floor(-1.2)", E::R(-2.0)), ("Trunc(-1.7)", E::R(-1.0)), ("Clamp(15, 0, 10)", E::I(10)),
    ("Clamp(0.5, 1, 2)", E::R(1.0)), ("Mod(7, 3)", E::I(1)), ("Mod(7.5, 2)", E::R(1.5)), ("Pow(2, 10)", E::R(1024.0)),
    ("Pow10(3)", E::R(1000.0)), ("Sqrt(16)", E::R(4.0)), ("Cbrt(27)", E::R(3.0)), ("Hypot(3, 4)", E::R(5.0)),
    ("Exp(0)", E::R(1.0)), ("Exp2(10)", E::R(1024.0)), ("Expm1(0)", E::R(0.0)), ("MathLog(1)", E::R(0.0)),
    ("Log10(1000)", E::R(3.0)), ("Log2(8)", E::R(3.0)), ("Log1p(0)", E::R(0.0)), ("Logb(8)", E::R(3.0)), ("Ilogb(8)", E::I(3)),
    ("Sin(0)", E::R(0.0)), ("Cos(0)", E::R(1.0)), ("Tan(0)", E::R(0.0)), ("Asin(1)", E::R(std::f64::consts::FRAC_PI_2)),
    ("Acos(1)", E::R(0.0)), ("Atan(1)", E::R(std::f64::consts::FRAC_PI_4)), ("Atan2(1, 1)", E::R(std::f64::consts::FRAC_PI_4)),
    ("Sinh(0)", E::R(0.0)), ("Cosh(0)", E::R(1.0)), ("Tanh(0)", E::R(0.0)), ("Asinh(0)", E::R(0.0)), ("Acosh(1)", E::R(0.0)),
    ("Atanh(0)", E::R(0.0)), ("Erf(1)", E::R(0.842_700_792_949_714_9)), ("Erfc(0)", E::R(1.0)),
    ("Erfinv(0.5)", E::R(0.476_936_276_204_469_9)), ("Erfcinv(1)", E::R(0.0)), ("Gamma(5)", E::R(24.0)),
    ("Gamma(0.5)", E::R(1.772_453_850_905_516)), ("J0(1)", E::R(0.765_197_686_557_966_6)),
    ("J1(1)", E::R(0.440_050_585_744_933_5)), ("Jn(2, 1)", E::R(0.114_903_484_931_900_5)),
    ("Copysign(3, -1)", E::R(-3.0)), ("Dim(5, 3)", E::R(2.0)), ("Dim(3, 5)", E::R(0.0)),
    ("Remainder(5, 3)", E::R(-1.0)), ("Remainder(7, 2)", E::R(-1.0)), ("Remainder(5, 2)", E::R(1.0)),
    ("Ldexp(0.5, 3)", E::R(4.0)), ("Signbit(-0.0)", E::B(true)), ("Signbit(1)", E::B(false)), ("IsNaN(NaN())", E::B(true)),
    ("IsInf(Pow(10, 400), 1)", E::B(true)), ("IsInf(1, 0)", E::B(false)),
    ("Float64bits(1.0)", E::I(4_607_182_418_800_017_408)), ("Float64frombits(4607182418800017408)", E::R(1.0)),
    // 13.11 geometry (one smoke case; the spatial suites cover the rest)
    ("CartesianDistance(0, 0, 3, 4)", E::R(5.0)),
];

#[test]
fn guide_functions_and_methods_evaluate_as_documented() {
    let mut failures = Vec::new();
    for (expr, want) in CASES {
        let mut ctx = context();
        match eval(&mut ctx, expr) {
            Ok(got) if matches(&got, want) => {}
            other => failures.push(format!("{expr} → {other:?}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases failed:\n{}",
        failures.len(),
        CASES.len(),
        failures.join("\n")
    );
}

/// Every `Sarita Stream` function named in that guide (Arena's own functions excluded).
#[rustfmt::skip]
const GUIDE_NAMES: &[&str] = &[
    "IsNil", "Coalesce", "IsZero", "NearlyEquals", "ApproxEquals", "Complete", "Changed", "Forget", "Assert",
    "AssertFact", "RetractFact", "StringContains", "StringStartsWith", "StringEndsWith", "StringLength", "ToUpper",
    "ToLower", "StringTrim", "StringReplace", "RegexMatch", "RegexFind", "RegexReplace", "Count", "Sum", "Avg",
    "ArrayContains", "Contains", "In", "ContainsStr", "ToJSON", "ParseJSON", "MergeJSON", "DateParse", "DateFormat",
    "TimeFormat", "MakeDate", "MakeDateTime", "MakeTime", "GetYear", "GetMonth", "GetDay", "GetHour", "GetMinute",
    "GetSecond", "GetTimeYear", "GetTimeMonth", "GetTimeDay", "GetTimeHour", "GetTimeMinute", "GetTimeSecond",
    "GetDayOfWeek", "DateAddSeconds", "DateAddMinutes", "DateAddHours", "DateAddDays", "DateAddMonths",
    "DateAddYears", "DateSubtractSeconds", "DateSubtractMinutes", "DateSubtractHours", "DateSubtractDays",
    "DateSubtractMonths", "DateSubtractYears", "DateDiffSeconds", "DateDiffMinutes", "DateDiffHours", "DateDiffDays",
    "DurationSeconds", "DurationMinutes", "DurationHours", "DurationDays", "IsBefore", "IsAfter", "IsTimeBefore",
    "IsTimeAfter", "IsSameDay", "IsBetweenDates", "Now", "Today", "IsPast", "IsFuture", "Log", "LogFormat",
    "Min", "Max", "Abs", "Round", "RoundToEven", "Ceil", "Floor", "Trunc", "Clamp", "Mod", "Pow", "Pow10", "Sqrt",
    "Cbrt", "Hypot", "Exp", "Exp2", "Expm1", "MathLog", "Log10", "Log2", "Log1p", "Logb", "Ilogb", "Sin", "Cos",
    "Tan", "Asin", "Acos", "Atan", "Atan2", "Sinh", "Cosh", "Tanh", "Asinh", "Acosh", "Atanh", "Erf", "Erfc",
    "Erfinv", "Erfcinv", "Gamma", "J0", "J1", "Jn", "Copysign", "Dim", "Remainder", "Ldexp", "Signbit", "IsNaN",
    "IsInf", "NaN", "Float64bits", "Float64frombits", "GeoDistance", "GeoDistance3D", "GeoBearing",
    "GeoDestination", "GeoCrossTrackDistance", "GeoWithin", "GeoContains", "GeoCircleContains", "GeoBBoxContains",
    "GeoIntersects", "GeoCentroid", "GeoLength", "GeohashEncode", "GeohashNeighbors", "QuadKeyEncode",
    "GeofenceDetectTransition", "CartesianDistance", "CartesianDistance3D", "CartesianAngle", "CartesianPointAt",
    "CartesianLineDistance", "CartesianCircleContains", "CartesianSphereContains", "CartesianBoxContains",
    "CartesianBox3DContains", "CartesianWithin", "CartesianContains", "CartesianFenceTransition",
    "CartesianFenceTransition3D", "CartesianCircleFenceTransition", "CartesianBoxFenceTransition",
    "CartesianBox3DFenceTransition", "CartesianSphereFenceTransition", "EvaluateSpatialPredicate",
];

#[test]
fn every_guide_function_is_registered() {
    let missing: Vec<_> = GUIDE_NAMES.iter().filter(|n| !is_builtin(n)).collect();
    assert!(missing.is_empty(), "not registered: {missing:?}");
}
