//! The wizard's five questions, as a state machine with no terminal in it.
//!
//! A key becomes a character, a character becomes an answer, and an answer
//! moves the step. That is all this file does, which is why the wizard is
//! tested without a terminal (spec 147, task 2).

use std::path::PathBuf;

use xlarge_harbor::Field;
use xlarge_harbor::{Answers, FieldError, Language};

/// Where the wizard is. The five questions, then the plan it made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The name people reach the stack at.
    Domain,
    /// The address the certificate is registered to.
    Email,
    /// Where the compose project is written.
    InstallDir,
    /// Where backups go.
    BackupDir,
    /// Which language the screens speak.
    Language,
    /// The five answers, shown together. Nothing is installed from here.
    Plan,
}

impl Step {
    /// How many questions there are.
    pub const TOTAL: usize = 5;

    /// The question's number, counting from one; the plan is the last number.
    pub fn number(self) -> usize {
        match self {
            Step::Domain => 1,
            Step::Email => 2,
            Step::InstallDir => 3,
            Step::BackupDir => 4,
            Step::Language | Step::Plan => 5,
        }
    }

    /// The dictionary code of this question's label.
    pub fn code(self) -> &'static str {
        match self {
            Step::Domain => "domain",
            Step::Email => "email",
            Step::InstallDir => "install_dir",
            Step::BackupDir => "backup_dir",
            Step::Language => "language",
            Step::Plan => "plan",
        }
    }

    /// The answer this question edits, if it edits one.
    pub fn field(self) -> Option<Field> {
        match self {
            Step::Domain => Some(Field::Domain),
            Step::Email => Some(Field::Email),
            Step::InstallDir => Some(Field::InstallDir),
            Step::BackupDir => Some(Field::BackupDir),
            Step::Language | Step::Plan => None,
        }
    }

    fn next(self) -> Self {
        match self {
            Step::Domain => Step::Email,
            Step::Email => Step::InstallDir,
            Step::InstallDir => Step::BackupDir,
            Step::BackupDir => Step::Language,
            Step::Language => Step::Plan,
            Step::Plan => Step::Plan,
        }
    }

    fn previous(self) -> Self {
        match self {
            Step::Domain => Step::Domain,
            Step::Email => Step::Domain,
            Step::InstallDir => Step::Email,
            Step::BackupDir => Step::InstallDir,
            Step::Language => Step::BackupDir,
            Step::Plan => Step::Language,
        }
    }
}

/// The five answers being made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wizard {
    answers: Answers,
    step: Step,
    buffer: String,
    error: Option<FieldError>,
}

impl Wizard {
    /// Start at the first question, with the defaults in the boxes.
    pub fn new(answers: Answers) -> Self {
        let buffer = answers.domain.clone();
        Self {
            answers,
            step: Step::Domain,
            buffer,
            error: None,
        }
    }

    /// Start again from the first question, keeping every answer.
    pub fn begin(&mut self) {
        self.step = Step::Domain;
        self.error = None;
        self.buffer = self.answers.domain.clone();
    }

    /// Where the wizard is.
    pub fn step(&self) -> Step {
        self.step
    }

    /// Whether the five answers are behind us and the plan is shown.
    pub fn is_plan(&self) -> bool {
        self.step == Step::Plan
    }

    /// The answers as they stand, including a half-typed one.
    pub fn answers(&self) -> &Answers {
        &self.answers
    }

    /// The text in the current box.
    pub fn buffer(&self) -> &str {
        &self.buffer
    }

    /// The last answer that could not be used, until it is edited.
    pub fn error(&self) -> Option<&FieldError> {
        self.error.as_ref()
    }

    /// Add a character to the current box.
    pub fn type_char(&mut self, character: char) {
        if self.step.field().is_some() {
            self.buffer.push(character);
            self.error = None;
        }
    }

    /// Remove the last character from the current box.
    pub fn backspace(&mut self) {
        if self.step.field().is_some() {
            self.buffer.pop();
            self.error = None;
        }
    }

    /// Take the current answer, check it, and move on. A bad answer stays on
    /// its question and says why.
    pub fn advance(&mut self) -> Result<(), FieldError> {
        if self.step == Step::Plan {
            return Ok(());
        }
        self.commit();
        if let Some(field) = self.step.field()
            && let Some(error) = self
                .answers
                .validate()
                .into_iter()
                .find(|error| error.field == field)
        {
            self.error = Some(error.clone());
            return Err(error);
        }
        self.step = self.step.next();
        self.error = None;
        self.buffer = self.text_for(self.step);
        Ok(())
    }

    /// Go back one question, keeping what was typed.
    pub fn back(&mut self) {
        if self.step == Step::Domain {
            return;
        }
        self.commit();
        self.step = self.step.previous();
        self.error = None;
        self.buffer = self.text_for(self.step);
    }

    /// Choose a language for the screens.
    pub fn set_language(&mut self, language: Language) {
        self.answers.language = language;
    }

    /// Choose the other language.
    pub fn toggle_language(&mut self) {
        self.answers.language = match self.answers.language {
            Language::En => Language::Tr,
            Language::Tr => Language::En,
        };
    }

    fn commit(&mut self) {
        match self.step {
            Step::Domain => self.answers.domain = self.buffer.trim().to_string(),
            Step::Email => self.answers.email = self.buffer.trim().to_string(),
            Step::InstallDir => self.answers.install_dir = PathBuf::from(self.buffer.trim()),
            Step::BackupDir => self.answers.backup_dir = PathBuf::from(self.buffer.trim()),
            Step::Language | Step::Plan => {}
        }
    }

    fn text_for(&self, step: Step) -> String {
        match step {
            Step::Domain => self.answers.domain.clone(),
            Step::Email => self.answers.email.clone(),
            Step::InstallDir => self.answers.install_dir.display().to_string(),
            Step::BackupDir => self.answers.backup_dir.display().to_string(),
            Step::Language | Step::Plan => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wizard() -> Wizard {
        Wizard::new(Answers {
            domain: "xl.example.com".into(),
            email: "admin@example.com".into(),
            install_dir: PathBuf::from("/opt/yerly-xl"),
            backup_dir: PathBuf::from("/var/backups/yerly-xl"),
            language: Language::En,
        })
    }

    #[test]
    fn the_wizard_starts_on_the_domain_with_its_default() {
        let wizard = wizard();
        assert_eq!(wizard.step(), Step::Domain);
        assert_eq!(wizard.buffer(), "xl.example.com");
        assert_eq!(wizard.error(), None);
        assert!(!wizard.is_plan());
    }

    #[test]
    fn five_questions_end_at_the_plan() {
        let mut wizard = wizard();
        assert_eq!(wizard.step().number(), 1);
        wizard.advance().expect("domain");
        assert_eq!(wizard.step(), Step::Email);
        wizard.advance().expect("email");
        assert_eq!(wizard.step(), Step::InstallDir);
        wizard.advance().expect("install dir");
        assert_eq!(wizard.step(), Step::BackupDir);
        wizard.advance().expect("backup dir");
        assert_eq!(wizard.step(), Step::Language);
        wizard.advance().expect("language");
        assert!(wizard.is_plan());
        assert_eq!(wizard.answers().domain, "xl.example.com");
    }

    #[test]
    fn typing_replaces_the_default_one_character_at_a_time() {
        let mut wizard = wizard();
        for _ in 0.."xl.example.com".len() {
            wizard.backspace();
        }
        for character in "lab.example.org".chars() {
            wizard.type_char(character);
        }
        wizard.advance().expect("domain");
        assert_eq!(wizard.answers().domain, "lab.example.org");
    }

    #[test]
    fn a_bad_answer_stays_on_its_question_and_says_why() {
        let mut wizard = wizard();
        for _ in 0.."xl.example.com".len() {
            wizard.backspace();
        }
        wizard.type_char('x');
        let error = wizard.advance().expect_err("refused");
        assert_eq!(error.field, Field::Domain);
        assert_eq!(error.code, "domain.invalid");
        assert_eq!(wizard.step(), Step::Domain);
        assert_eq!(
            wizard.error().map(|error| error.code.as_str()),
            Some("domain.invalid")
        );
        // Editing the answer takes the complaint away.
        wizard.type_char('l');
        assert!(wizard.error().is_none());
    }

    #[test]
    fn an_address_without_an_at_sign_is_refused() {
        let mut wizard = wizard();
        wizard.advance().expect("domain");
        for _ in 0.."admin@example.com".len() {
            wizard.backspace();
        }
        for character in "admin.example.com".chars() {
            wizard.type_char(character);
        }
        let error = wizard.advance().expect_err("refused");
        assert_eq!(error.field, Field::Email);
        assert_eq!(wizard.step(), Step::Email);
    }

    #[test]
    fn back_keeps_what_was_typed() {
        let mut wizard = wizard();
        wizard.advance().expect("domain");
        wizard.type_char('!');
        wizard.back();
        assert_eq!(wizard.step(), Step::Domain);
        wizard.advance().expect("domain");
        assert_eq!(wizard.buffer(), "admin@example.com!");
    }

    #[test]
    fn back_on_the_first_question_changes_nothing() {
        let mut wizard = wizard();
        wizard.back();
        assert_eq!(wizard.step(), Step::Domain);
    }

    #[test]
    fn the_language_question_switches_and_keeps_the_choice() {
        let mut wizard = wizard();
        for _ in 0..4 {
            wizard.advance().expect("a valid default");
        }
        assert_eq!(wizard.step(), Step::Language);
        assert_eq!(wizard.answers().language, Language::En);
        wizard.toggle_language();
        assert_eq!(wizard.answers().language, Language::Tr);
        wizard.advance().expect("language");
        assert!(wizard.is_plan());
        assert_eq!(wizard.answers().language, Language::Tr);
    }

    #[test]
    fn typing_does_nothing_on_the_language_question_or_the_plan() {
        let mut wizard = wizard();
        for _ in 0..4 {
            wizard.advance().expect("a valid default");
        }
        wizard.type_char('x');
        assert!(wizard.buffer().is_empty());
        wizard.advance().expect("language");
        wizard.type_char('y');
        assert!(wizard.buffer().is_empty());
    }
}
