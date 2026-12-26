// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Recursive-descent precedence-climbing expression parser.

use crate::ast::expr::{BinaryOp, ExpressionNode, UnaryOp};
use crate::ast::path::PathStep;
use crate::error::{Result, StreamError};
use crate::parser::rule_parser::GRLParser;
use crate::parser::token::GRLToken;

impl GRLParser {
    /// Parses an expression using precedence climbing.
    ///
    /// # Errors
    /// Returns [`StreamError::ParseError`] on syntax error.
    pub fn parse_expression(&mut self) -> Result<ExpressionNode> {
        self.parse_ternary()
    }

    fn parse_ternary(&mut self) -> Result<ExpressionNode> {
        let condition = self.parse_or()?;
        if self.match_token(&GRLToken::QuestionMark) {
            let true_branch = self.parse_expression()?;
            self.consume(&GRLToken::Colon, "':' in ternary conditional expression")?;
            let false_branch = self.parse_ternary()?;
            Ok(ExpressionNode::Ternary {
                condition: Box::new(condition),
                true_branch: Box::new(true_branch),
                false_branch: Box::new(false_branch),
            })
        } else {
            Ok(condition)
        }
    }

    fn parse_or(&mut self) -> Result<ExpressionNode> {
        let mut left = self.parse_and()?;
        while self.match_token(&GRLToken::Or) {
            let right = self.parse_and()?;
            left = ExpressionNode::Binary {
                op: BinaryOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<ExpressionNode> {
        let mut left = self.parse_equality()?;
        while self.match_token(&GRLToken::And) {
            let right = self.parse_equality()?;
            left = ExpressionNode::Binary {
                op: BinaryOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<ExpressionNode> {
        let mut left = self.parse_comparison()?;
        loop {
            if self.match_token(&GRLToken::Equal) {
                let right = self.parse_comparison()?;
                left = ExpressionNode::Binary {
                    op: BinaryOp::Equal,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else if self.match_token(&GRLToken::NotEqual) {
                let right = self.parse_comparison()?;
                left = ExpressionNode::Binary {
                    op: BinaryOp::NotEqual,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<ExpressionNode> {
        let mut left = self.parse_term()?;
        loop {
            let op = if self.match_token(&GRLToken::LessThan) {
                Some(BinaryOp::LessThan)
            } else if self.match_token(&GRLToken::LessThanOrEqual) {
                Some(BinaryOp::LessThanOrEqual)
            } else if self.match_token(&GRLToken::GreaterThan) {
                Some(BinaryOp::GreaterThan)
            } else if self.match_token(&GRLToken::GreaterThanOrEqual) {
                Some(BinaryOp::GreaterThanOrEqual)
            } else if self.match_token(&GRLToken::RegexMatch) {
                Some(BinaryOp::RegexMatch)
            } else if self.match_token(&GRLToken::NotRegexMatch) {
                Some(BinaryOp::NotRegexMatch)
            } else if self.match_token(&GRLToken::In) {
                Some(BinaryOp::In)
            } else if self.check(&GRLToken::Not) && self.check_next(&GRLToken::In) {
                self.advance();
                self.advance();
                Some(BinaryOp::NotIn)
            } else {
                None
            };

            if let Some(bin_op) = op {
                let right = self.parse_term()?;
                left = ExpressionNode::Binary {
                    op: bin_op,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<ExpressionNode> {
        let mut left = self.parse_factor()?;
        loop {
            if self.match_token(&GRLToken::Plus) {
                let right = self.parse_factor()?;
                left = ExpressionNode::Binary {
                    op: BinaryOp::Add,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else if self.match_token(&GRLToken::Minus) {
                let right = self.parse_factor()?;
                left = ExpressionNode::Binary {
                    op: BinaryOp::Subtract,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<ExpressionNode> {
        let mut left = self.parse_unary()?;
        loop {
            if self.match_token(&GRLToken::Multiply) {
                let right = self.parse_unary()?;
                left = ExpressionNode::Binary {
                    op: BinaryOp::Multiply,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else if self.match_token(&GRLToken::Divide) {
                let right = self.parse_unary()?;
                left = ExpressionNode::Binary {
                    op: BinaryOp::Divide,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else if self.match_token(&GRLToken::Modulo) {
                let right = self.parse_unary()?;
                left = ExpressionNode::Binary {
                    op: BinaryOp::Modulo,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<ExpressionNode> {
        if self.match_token(&GRLToken::Not) {
            let operand = self.parse_unary()?;
            return Ok(ExpressionNode::Unary {
                op: UnaryOp::Not,
                operand: Box::new(operand),
            });
        }
        if self.match_token(&GRLToken::Minus) {
            let operand = self.parse_unary()?;
            return Ok(ExpressionNode::Unary {
                op: UnaryOp::Negate,
                operand: Box::new(operand),
            });
        }
        if self.match_token(&GRLToken::Plus) {
            let operand = self.parse_unary()?;
            return Ok(ExpressionNode::Unary {
                op: UnaryOp::Plus,
                operand: Box::new(operand),
            });
        }
        self.parse_primary()
    }

    pub(crate) fn parse_postfix_chain(
        &mut self,
        mut base: ExpressionNode,
    ) -> Result<ExpressionNode> {
        while self.check(&GRLToken::Dot) || self.check(&GRLToken::LeftBracket) {
            if self.match_token(&GRLToken::Dot) {
                let member_tok = self.advance();
                let member_name = if let Some(name) = member_tok.token.identifier_or_keyword_name()
                {
                    name.to_string()
                } else {
                    return Err(StreamError::ParseError {
                        line: member_tok.span.start.line,
                        column: member_tok.span.start.column,
                        message: format!(
                            "expected identifier after '.', got '{}'",
                            member_tok.token
                        ),
                    });
                };
                if self.check(&GRLToken::LeftParen) {
                    let args = self.parse_argument_list()?;
                    base = ExpressionNode::MethodCall {
                        target: Box::new(base),
                        method: member_name,
                        arguments: args,
                    };
                } else if let ExpressionNode::Variable(mut steps) = base {
                    steps.push(PathStep::Member(member_name));
                    base = ExpressionNode::Variable(steps);
                } else {
                    base = ExpressionNode::MethodCall {
                        target: Box::new(base),
                        method: member_name,
                        arguments: Vec::new(),
                    };
                }
            } else if self.match_token(&GRLToken::LeftBracket) {
                let index_expr = self.parse_expression()?;
                self.consume(&GRLToken::RightBracket, "']' after subscript index")?;
                if let ExpressionNode::Variable(mut steps) = base {
                    steps.push(PathStep::Index(Box::new(index_expr)));
                    base = ExpressionNode::Variable(steps);
                } else {
                    let loc = self.peek_location();
                    return Err(StreamError::ParseError {
                        line: loc.line,
                        column: loc.column,
                        message: "subscript index is only supported on variable paths".into(),
                    });
                }
            }
        }
        Ok(base)
    }
}
