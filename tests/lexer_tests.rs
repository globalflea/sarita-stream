// Copyright (c) 2026 the Sarita project authors

//! Integration tests for the GRL lexer and tokenization pipeline.

use sarita_stream::parser::{GRLLexer, GRLToken};

#[test]
fn tokenize_rule_header_and_blocks() {
    let script = r#"
    // QUARTER rule sample
    rule QUARTER_C_Pass salience 80 agenda "daily" {
        when Item.hasEPS == true && Item.epsPass == true
        then
            RecordResult("C", 17.0);
            Retract("QUARTER_C_Pass");
    }
    "#;
    let mut lexer = GRLLexer::new(script);
    let tokens = lexer.tokenize_all().expect("tokenization should succeed");
    assert_eq!(tokens[0], GRLToken::Rule);
    assert_eq!(tokens[1], GRLToken::Identifier("QUARTER_C_Pass".into()));
    assert_eq!(tokens[2], GRLToken::Salience);
    assert_eq!(tokens[3], GRLToken::IntegerLiteral(80));
    assert_eq!(tokens[4], GRLToken::Agenda);
    assert_eq!(tokens[5], GRLToken::StringLiteral("daily".into()));
    assert_eq!(tokens[6], GRLToken::LeftBrace);
    assert_eq!(tokens[7], GRLToken::When);
}

#[test]
fn tokenize_numbers_floats_and_scientific() {
    let script = "123 42.75 .5 1.23e-4 5E+6";
    let mut lexer = GRLLexer::new(script);
    let tokens = lexer.tokenize_all().expect("tokens");
    assert_eq!(tokens[0], GRLToken::IntegerLiteral(123));
    assert_eq!(tokens[1], GRLToken::RealLiteral(42.75));
    assert_eq!(tokens[2], GRLToken::RealLiteral(0.5));
    assert_eq!(tokens[3], GRLToken::RealLiteral(1.23e-4));
    assert_eq!(tokens[4], GRLToken::RealLiteral(5e6));
}

#[test]
fn integer_overflow_eliminates_ref_bug_004() {
    let script = "99999999999999999999999999999999999999999";
    let mut lexer = GRLLexer::new(script);
    let err = lexer.next_token().unwrap_err();
    assert!(err.to_string().contains("exceeds 64-bit signed bounds"));
}

#[test]
fn unterminated_block_comment_eliminates_ref_bug_005() {
    let script = "rule Test { /* unclosed comment";
    let mut lexer = GRLLexer::new(script);
    let _ = lexer.next_token().unwrap();
    let _ = lexer.next_token().unwrap();
    let _ = lexer.next_token().unwrap();
    let err = lexer.next_token().unwrap_err();
    assert!(err.to_string().contains("Unterminated block comment"));
}

#[test]
fn string_escapes_and_unterminated_error() {
    let mut lexer = GRLLexer::new(r#""Hello\n\t\"World\"""#);
    assert_eq!(
        lexer.next_token().unwrap(),
        GRLToken::StringLiteral("Hello\n\t\"World\"".into())
    );

    let mut unclosed = GRLLexer::new("\"unclosed string");
    assert!(unclosed.next_token().is_err());
}

#[test]
fn comparison_and_logical_operators() {
    let mut lexer = GRLLexer::new("== != <= >= =~ !~ && || ! += -=");
    let tokens = lexer.tokenize_all().expect("all tokens");
    assert_eq!(tokens[0], GRLToken::Equal);
    assert_eq!(tokens[1], GRLToken::NotEqual);
    assert_eq!(tokens[2], GRLToken::LessThanOrEqual);
    assert_eq!(tokens[3], GRLToken::GreaterThanOrEqual);
    assert_eq!(tokens[4], GRLToken::RegexMatch);
    assert_eq!(tokens[5], GRLToken::NotRegexMatch);
    assert_eq!(tokens[6], GRLToken::And);
    assert_eq!(tokens[7], GRLToken::Or);
    assert_eq!(tokens[8], GRLToken::Not);
    assert_eq!(tokens[9], GRLToken::AddAssign);
    assert_eq!(tokens[10], GRLToken::SubAssign);
}

#[test]
fn single_ampersand_and_pipe_errors() {
    let mut lexer = GRLLexer::new("&");
    let err = lexer.next_token().unwrap_err();
    assert!(err.to_string().contains("Did you mean '&&'?"));

    let mut lexer = GRLLexer::new("|");
    let err = lexer.next_token().unwrap_err();
    assert!(err.to_string().contains("Did you mean '||'?"));
}

#[test]
fn method_call_on_number() {
    let mut lexer = GRLLexer::new("10.toString()");
    let tokens = lexer.tokenize_all().expect("method call tokens");
    assert_eq!(tokens[0], GRLToken::IntegerLiteral(10));
    assert_eq!(tokens[1], GRLToken::Dot);
    assert_eq!(tokens[2], GRLToken::Identifier("toString".into()));
}

#[test]
fn nested_block_comments() {
    let script = "rule Test /* outer /* inner */ still comment */ salience 10 { }";
    let mut lexer = GRLLexer::new(script);
    let tokens = lexer.tokenize_all().expect("tokens");
    assert_eq!(tokens[0], GRLToken::Rule);
    assert_eq!(tokens[1], GRLToken::Identifier("Test".into()));
    assert_eq!(tokens[2], GRLToken::Salience);
    assert_eq!(tokens[3], GRLToken::IntegerLiteral(10));
}

#[test]
fn string_escapes_ref_bug_006() {
    let mut lexer = GRLLexer::new(r#""Line1\r\nLine2\0End""#);
    assert_eq!(
        lexer.next_token().unwrap(),
        GRLToken::StringLiteral("Line1\r\nLine2\0End".into())
    );
}

#[test]
fn unicode_and_source_span_tracking() {
    let script = "rule 速度 \"🚀 Rocket\" salience 5 { }";
    let mut lexer = GRLLexer::new(script);
    let located = lexer.tokenize_located().expect("located tokens");
    assert_eq!(located[0].token, GRLToken::Rule);
    assert_eq!(located[0].span.start.offset, 0);
    assert_eq!(located[0].span.end.offset, 4);
    assert_eq!(located[1].token, GRLToken::Identifier("速度".into()));
    assert_eq!(located[1].span.start.offset, 5);
    // '速' is 3 bytes + '度' is 3 bytes = 6 bytes. 5 + 6 = 11
    assert_eq!(located[1].span.end.offset, 11);
    assert_eq!(
        located[2].token,
        GRLToken::StringLiteral("🚀 Rocket".into())
    );
    // string starts after space (offset 12) and ends at offset 25
    assert_eq!(located[2].span.start.offset, 12);
}
