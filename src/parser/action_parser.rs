// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Subroutines for parsing action statements and variable paths in `then` clauses.

use crate::ast::action::ActionNode;
use crate::ast::expr::ExpressionNode;
use crate::ast::path::PathStep;
use crate::error::{Result, StreamError};
use crate::parser::rule_parser::GRLParser;
use crate::parser::token::GRLToken;

impl GRLParser {
    /// Parses a single action statement in a rule `then` block.
    ///
    /// # Errors
    /// Returns [`StreamError::ParseError`] on syntax error.
    pub fn parse_action(&mut self) -> Result<ActionNode> {
        if let Some(action) = self.parse_control_action()? {
            return Ok(action);
        }
        if let Some(action) = self.parse_local_or_loop_action()? {
            return Ok(action);
        }
        self.parse_path_action()
    }

    fn parse_control_action(&mut self) -> Result<Option<ActionNode>> {
        // Complete() action signal
        if self.peek() == &GRLToken::Identifier("Complete".into())
            && self.check_next(&GRLToken::LeftParen)
        {
            self.advance();
            self.consume(&GRLToken::LeftParen, "'(' for Complete()")?;
            self.consume(&GRLToken::RightParen, "')' for Complete()")?;
            self.consume(&GRLToken::Semicolon, "';' after Complete() statement")?;
            return Ok(Some(ActionNode::Complete));
        }

        // Retract("RuleName") action signal
        if self.peek() == &GRLToken::Identifier("Retract".into())
            && self.check_next(&GRLToken::LeftParen)
        {
            self.advance();
            self.consume(&GRLToken::LeftParen, "'(' for Retract()")?;
            let target_tok = self.advance();
            let target_rule = match target_tok.token {
                GRLToken::StringLiteral(s) => s,
                other => {
                    return Err(StreamError::ParseError {
                        line: target_tok.span.start.line,
                        column: target_tok.span.start.column,
                        message: format!(
                            "expected string literal of rule name in Retract(), got '{other}'"
                        ),
                    });
                }
            };
            self.consume(&GRLToken::RightParen, "')' for Retract()")?;
            self.consume(&GRLToken::Semicolon, "';' after Retract() statement")?;
            return Ok(Some(ActionNode::Retract(target_rule)));
        }

        // Delete action: delete(Path); or delete Path;
        if self.match_token(&GRLToken::Delete) {
            let has_paren = self.match_token(&GRLToken::LeftParen);
            let path = self.parse_variable_path()?;
            if has_paren {
                self.consume(&GRLToken::RightParen, "')' after delete(path)")?;
            }
            self.consume(&GRLToken::Semicolon, "';' after delete statement")?;
            return Ok(Some(ActionNode::Delete(path)));
        }

        // Standalone function call: FuncName(args);
        if let GRLToken::Identifier(name) = self.peek() {
            if self.check_next(&GRLToken::LeftParen) {
                let func_name = name.clone();
                self.advance();
                let args = self.parse_argument_list()?;
                self.consume(&GRLToken::Semicolon, "';' after function call statement")?;
                return Ok(Some(ActionNode::FunctionCall {
                    name: func_name,
                    arguments: args,
                }));
            }
        }

        Ok(None)
    }

    fn parse_local_or_loop_action(&mut self) -> Result<Option<ActionNode>> {
        // Local variable declaration: local path = expr;
        if self.match_token(&GRLToken::Local) {
            let path = self.parse_variable_path()?;
            self.consume(&GRLToken::Assign, "'=' in local variable declaration")?;
            let value = self.parse_expression()?;
            self.consume(&GRLToken::Semicolon, "';' after local variable declaration")?;
            return Ok(Some(ActionNode::LocalAssign {
                target: path,
                value,
            }));
        }

        // For-in iterative loop: for $item in Collection { ... }
        if self.match_token(&GRLToken::For) {
            let item_tok = self.advance();
            let item_var = match item_tok.token {
                GRLToken::Identifier(s) => s,
                other => {
                    return Err(StreamError::ParseError {
                        line: item_tok.span.start.line,
                        column: item_tok.span.start.column,
                        message: format!("expected variable identifier after 'for', got '{other}'"),
                    });
                }
            };
            self.consume(&GRLToken::In, "'in' after variable in for-in loop")?;
            let collection = self.parse_expression()?;
            self.consume(&GRLToken::LeftBrace, "'{' opening for-in loop body")?;
            let mut body = Vec::new();
            while !self.check(&GRLToken::RightBrace) && !self.is_at_end() {
                body.push(self.parse_action()?);
            }
            self.consume(&GRLToken::RightBrace, "'}' closing for-in loop body")?;
            let _ = self.match_token(&GRLToken::Semicolon);
            return Ok(Some(ActionNode::ForEach {
                item_var,
                collection,
                body,
            }));
        }

        Ok(None)
    }

    fn parse_path_action(&mut self) -> Result<ActionNode> {
        let path = self.parse_variable_path()?;
        if self.match_token(&GRLToken::Assign) {
            let value = self.parse_expression()?;
            self.consume(&GRLToken::Semicolon, "';' after assignment statement")?;
            Ok(ActionNode::Assign {
                target: path,
                value,
            })
        } else if self.match_token(&GRLToken::AddAssign) {
            let value = self.parse_expression()?;
            self.consume(&GRLToken::Semicolon, "';' after '+=' assignment statement")?;
            Ok(ActionNode::AddAssign {
                target: path,
                value,
            })
        } else if self.match_token(&GRLToken::SubAssign) {
            let value = self.parse_expression()?;
            self.consume(&GRLToken::Semicolon, "';' after '-=' assignment statement")?;
            Ok(ActionNode::SubAssign {
                target: path,
                value,
            })
        } else if let Some(PathStep::Call { .. }) = path.last() {
            self.consume(&GRLToken::Semicolon, "';' after method call statement")?;
            Ok(ActionNode::MethodCall(path))
        } else {
            let loc = self.peek_location();
            Err(StreamError::ParseError {
                line: loc.line,
                column: loc.column,
                message: format!(
                    "expected assignment operator ('=', '+=', '-=') or method call, got '{}'",
                    self.peek()
                ),
            })
        }
    }

    pub(crate) fn parse_variable_path(&mut self) -> Result<Vec<PathStep>> {
        let mut steps = Vec::new();
        let first = self.advance();
        let first_name = if let Some(name) = first.token.identifier_or_keyword_name() {
            name.to_string()
        } else {
            return Err(StreamError::ParseError {
                line: first.span.start.line,
                column: first.span.start.column,
                message: format!("expected variable identifier, got '{}'", first.token),
            });
        };

        if self.check(&GRLToken::LeftParen) {
            let args = self.parse_argument_list()?;
            steps.push(PathStep::Call {
                method: first_name,
                arguments: args,
            });
        } else {
            steps.push(PathStep::Member(first_name));
        }

        while self.check(&GRLToken::Dot) || self.check(&GRLToken::LeftBracket) {
            if self.match_token(&GRLToken::Dot) {
                let next_tok = self.advance();
                let part = if let Some(name) = next_tok.token.identifier_or_keyword_name() {
                    name.to_string()
                } else {
                    return Err(StreamError::ParseError {
                        line: next_tok.span.start.line,
                        column: next_tok.span.start.column,
                        message: format!(
                            "expected member identifier after '.', got '{}'",
                            next_tok.token
                        ),
                    });
                };

                if self.check(&GRLToken::LeftParen) {
                    let args = self.parse_argument_list()?;
                    steps.push(PathStep::Call {
                        method: part,
                        arguments: args,
                    });
                } else {
                    steps.push(PathStep::Member(part));
                }
            } else if self.match_token(&GRLToken::LeftBracket) {
                let index_expr = self.parse_expression()?;
                self.consume(
                    &GRLToken::RightBracket,
                    "']' to close array/subscript index",
                )?;
                steps.push(PathStep::Index(Box::new(index_expr)));
            }
        }

        Ok(steps)
    }

    pub(crate) fn parse_argument_list(&mut self) -> Result<Vec<ExpressionNode>> {
        self.consume(&GRLToken::LeftParen, "'('")?;
        let mut args = Vec::new();
        if !self.check(&GRLToken::RightParen) {
            loop {
                args.push(self.parse_expression()?);
                if !self.match_token(&GRLToken::Comma) {
                    break;
                }
            }
        }
        self.consume(&GRLToken::RightParen, "')'")?;
        Ok(args)
    }
}
