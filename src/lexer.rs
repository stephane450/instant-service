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
use logos::Logos;

#[derive(Logos, Debug, Clone, PartialEq)]
#[logos(skip r"[ \t\r\n\f]+")]
#[logos(skip r"//[^\r\n]*")]
pub enum Token {
    #[regex(r"[0-9]+\.[0-9]+", |lex| lex.slice().parse::<f64>().ok())]
    Float(f64),

    #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().ok())]
    Integer(i64),

    #[regex(r#""([^"\\]|\\.)*""#, |lex| {
        let s = lex.slice();
        // Enlever les guillemets et gérer les échappements basiques
        let content = &s[1..s.len()-1];
        Some(content.replace("\\n", "\n").replace("\\t", "\t").replace("\\\"", "\"").replace("\\\\", "\\"))
    })]
    StringLiteral(String),

    #[token("+")]
    Plus,

    #[token("-")]
    Minus,

    #[token("*")]
    Star,

    #[token("/")]
    Slash,

    #[token("(")]
    LParen,

    #[token(")")]
    RParen,

    #[token("[")]
    LBracket,

    #[token("]")]
    RBracket,

    #[token("=")]
    Equals,

    #[token(";")]
    Semicolon,

    #[token("var")]
    Var,

    #[token("if")]
    If,

    #[token("else")]
    Else,

    #[token("while")]
    While,

    #[token("foreach")]
    Foreach,

    #[token("in")]
    In,

    #[token("{")]
    LBrace,

    #[token("}")]
    RBrace,

    #[token("end")]
    End,

    #[token("<")]
    Less,

    #[token(">")]
    Greater,

    #[token("==")]
    EqualEqual,

    #[token("!=")]
    NotEqual,

    #[token("!")]
    Bang,

    #[token("<=")]
    LessEqual,

    #[token(">=")]
    GreaterEqual,

    #[token("&&")]
    AndAnd,

    #[token("||")]
    PipePipe,

    #[token("template")]
    Template,

    #[token("extends")]
    Extends,

    #[token("attribute")]
    Attribute,


    #[token("historized")]
    Historized,
    #[token("%")]
    Percent,
    #[token("published")]
    Published,

    #[token("alarm")]
    Alarm,
    #[token("when")]
    When,

    #[token("global")]
    Global,

    #[token("int")]
    TypeInteger,

    #[token("float")]
    TypeFloat,

    #[token("string")]
    TypeString,

    #[token("bool")]
    TypeBoolean,

    #[token("void")]
    TypeVoid,

    #[token("list")]
    TypeList,

    #[token("map")]
    TypeMap,

    #[token("new")]
    New,

    #[token("function")]
    Function,

    #[token("return")]
    Return,

    #[token("null")]
    Null,

    #[token("true")]
    True,

    #[token("false")]
    False,

    #[token("spawn")]
    Spawn,

    #[token("join")]
    Join,

    #[token("locked")]
    Locked,

    #[token(":")]
    Colon,

    #[token(".")]
    Dot,

    #[token(",")]
    Comma,

    #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*", |lex| lex.slice().to_string())]
    Identifier(String),

    #[token("@version")]
    AtVersion,
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Token::Float(v) => write!(f, "{}", v),
            Token::Integer(v) => write!(f, "{}", v),
            Token::StringLiteral(s) => write!(f, "\"{}\"", s),
            Token::Identifier(s) => write!(f, "{}", s),
            Token::Plus => write!(f, "+"),
            Token::Minus => write!(f, "-"),
            Token::Star => write!(f, "*"),
            Token::Slash => write!(f, "/"),
            Token::LParen => write!(f, "("),
            Token::RParen => write!(f, ")"),
            Token::LBracket => write!(f, "["),
            Token::RBracket => write!(f, "]"),
            Token::LBrace => write!(f, "{{"),
            Token::RBrace => write!(f, "}}"),
            Token::Equals => write!(f, "="),
            Token::EqualEqual => write!(f, "=="),
            Token::NotEqual => write!(f, "!="),
            Token::Less => write!(f, "<"),
            Token::Greater => write!(f, ">"),
            Token::LessEqual => write!(f, "<="),
            Token::GreaterEqual => write!(f, ">="),
            Token::AndAnd => write!(f, "&&"),
            Token::PipePipe => write!(f, "||"),
            Token::Bang => write!(f, "!"),
            Token::Semicolon => write!(f, ";"),
            Token::Colon => write!(f, ":"),
            Token::Dot => write!(f, "."),
            Token::Comma => write!(f, ","),
            Token::Var => write!(f, "var"),
            Token::If => write!(f, "if"),
            Token::Else => write!(f, "else"),
            Token::While => write!(f, "while"),
            Token::Foreach => write!(f, "foreach"),
            Token::In => write!(f, "in"),
            Token::End => write!(f, "end"),
            Token::Template => write!(f, "template"),
            Token::Extends => write!(f, "extends"),
            Token::Attribute => write!(f, "attribute"),
            Token::Historized => write!(f, "historized"),
            Token::Percent => write!(f, "%"),
            Token::Published => write!(f, "published"),
            Token::Alarm => write!(f, "alarm"),
            Token::When => write!(f, "when"),
            Token::Global => write!(f, "global"),
            Token::TypeInteger => write!(f, "int"),
            Token::TypeFloat => write!(f, "float"),
            Token::TypeString => write!(f, "string"),
            Token::TypeBoolean => write!(f, "bool"),
            Token::TypeVoid => write!(f, "void"),
            Token::TypeList => write!(f, "list"),
            Token::TypeMap => write!(f, "map"),
            Token::New => write!(f, "new"),
            Token::Function => write!(f, "function"),
            Token::Return => write!(f, "return"),
            Token::Null => write!(f, "null"),
            Token::True => write!(f, "true"),
            Token::False => write!(f, "false"),
            Token::Spawn => write!(f, "spawn"),
            Token::Join => write!(f, "join"),
            Token::Locked => write!(f, "locked"),
            Token::AtVersion => write!(f, "@version"),
        }
    }
}

pub type Spanned<T> = (usize, T, usize);

pub struct Lexer<'input> {
    token_stream: logos::Lexer<'input, Token>,
}

impl<'input> Lexer<'input> {
    pub fn new(input: &'input str) -> Self {
        Self {
            token_stream: Token::lexer(input),
        }
    }
}

impl<'input> Iterator for Lexer<'input> {
    type Item = Result<Spanned<Token>, String>;

    fn next(&mut self) -> Option<Self::Item> {
        let token = self.token_stream.next()?;
        let span = self.token_stream.span();

        match token {
            Ok(t) => Some(Ok((span.start, t, span.end))),
            Err(_) => Some(Err(format!("Erreur lexicale à la position {}", span.start))),
        }
    }
}
