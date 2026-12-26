// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Subroutines for parsing primary expressions, literals, and quantifiers.

use crate::ast::expr::ExpressionNode;
use crate::ast::path::PathStep;
use crate::error::{Result, StreamError};
use crate::model::fact_value::FactValue;
use crate::parser::rule_parser::GRLParser;
use crate::parser::token::GRLToken;

impl GRLParser {
    pub(crate) fn parse_primary(&mut self) -> Result<ExpressionNode> {
        let base = self.parse_atomic_primary()?;
        self.parse_postfix_chain(base)
    }

    fn parse_atomic_primary(&mut self) -> Result<ExpressionNode> {
        if self.match_token(&GRLToken::True) {
            return Ok(ExpressionNode::Literal(FactValue::Boolean(true)));
        }
        if self.match_token(&GRLToken::False) {
            return Ok(ExpressionNode::Literal(FactValue::Boolean(false)));
        }
        if self.match_token(&GRLToken::Nil) {
            return Ok(ExpressionNode::Literal(FactValue::Null));
        }
        if let GRLToken::IntegerLiteral(val) = self.peek() {
            let v = *val;
            self.advance();
            return Ok(ExpressionNode::Literal(FactValue::Integer(v)));
        }
        if let GRLToken::RealLiteral(val) = self.peek() {
            let v = *val;
            self.advance();
            return Ok(ExpressionNode::Literal(FactValue::Real(v)));
        }
        if let GRLToken::StringLiteral(val) = self.peek() {
            let s = val.clone();
            self.advance();
            return Ok(ExpressionNode::Literal(FactValue::String(s)));
        }
        if self.match_token(&GRLToken::LeftParen) {
            let expr = self.parse_expression()?;
            self.consume(&GRLToken::RightParen, "')' after grouped expression")?;
            return Ok(expr);
        }
        if self.match_token(&GRLToken::LeftBracket) {
            return self.parse_array_literal();
        }
        if self.match_token(&GRLToken::LeftBrace) {
            return self.parse_object_literal();
        }
        if self.match_token(&GRLToken::All) || self.match_token(&GRLToken::Any) {
            return self.parse_quantifier();
        }
        if let GRLToken::Identifier(_) = self.peek() {
            let path = self.parse_variable_path()?;
            if path.len() == 1 {
                if let PathStep::Call { method, arguments } = &path[0] {
                    return Ok(ExpressionNode::FunctionCall {
                        name: method.clone(),
                        arguments: arguments.clone(),
                    });
                }
            }
            return Ok(ExpressionNode::Variable(path));
        }

        let loc = self.peek_location();
        Err(StreamError::ParseError {
            line: loc.line,
            column: loc.column,
            message: format!("unexpected token '{}' in expression", self.peek()),
        })
    }

    fn parse_array_literal(&mut self) -> Result<ExpressionNode> {
        let mut elements = Vec::new();
        if !self.check(&GRLToken::RightBracket) {
            loop {
                elements.push(self.parse_expression()?);
                if !self.match_token(&GRLToken::Comma) {
                    break;
                }
            }
        }
        self.consume(&GRLToken::RightBracket, "']' to close array literal")?;
        Ok(ExpressionNode::ArrayLiteral(elements))
    }

    fn parse_object_literal(&mut self) -> Result<ExpressionNode> {
        let mut properties = Vec::new();
        if !self.check(&GRLToken::RightBrace) {
            loop {
                let key_tok = self.advance();
                let key = if let Some(name) = key_tok.token.identifier_or_keyword_name() {
                    name.to_string()
                } else if let Some(s) = key_tok.token.string_literal_value() {
                    s.to_string()
                } else {
                    return Err(StreamError::ParseError {
                        line: key_tok.span.start.line,
                        column: key_tok.span.start.column,
                        message: format!("expected property key, got '{}'", key_tok.token),
                    });
                };
                self.consume(&GRLToken::Colon, "':' after property key in object literal")?;
                let val = self.parse_expression()?;
                properties.push((key, val));
                if !self.match_token(&GRLToken::Comma) {
                    break;
                }
            }
        }
        self.consume(&GRLToken::RightBrace, "'}' to close object literal")?;
        Ok(ExpressionNode::ObjectLiteral(properties))
    }

    fn parse_quantifier(&mut self) -> Result<ExpressionNode> {
        let is_all = self.previous().token == GRLToken::All;
        let item_tok = self.advance();
        let item_var = match item_tok.token {
            GRLToken::Identifier(s) => s,
            other => {
                return Err(StreamError::ParseError {
                    line: item_tok.span.start.line,
                    column: item_tok.span.start.column,
                    message: format!("expected identifier after quantifier, got '{other}'"),
                });
            }
        };
        self.consume(&GRLToken::In, "'in' after variable in quantifier")?;
        let collection = self.parse_primary()?;
        self.consume(
            &GRLToken::Colon,
            "':' after collection in quantifier expression",
        )?;
        let predicate = self.parse_expression()?; // full expression
        if is_all {
            Ok(ExpressionNode::All {
                item_var,
                collection: Box::new(collection),
                predicate: Box::new(predicate),
            })
        } else {
            Ok(ExpressionNode::Any {
                item_var,
                collection: Box::new(collection),
                predicate: Box::new(predicate),
            })
        }
    }
}
