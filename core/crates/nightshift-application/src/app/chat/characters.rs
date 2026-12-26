//! The characters a conversation can act as: the person's book, and choosing one for a
//! conversation.

use super::{Applied, Book, CharacterSource, Chat, ChatError, Summary, Weak};
use nightshift_domain::character::Character;

impl Chat {
    /// Read the person's characters from `source` from now on, for as long as it lives.
    pub fn resolve_characters(&self, source: Weak<dyn CharacterSource>) {
        *self
            .characters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(source);
    }

    /// The source of the person's characters, while it lives; `None` before one is given.
    ///
    /// # Errors
    /// The source has closed.
    pub(super) fn source(&self) -> Result<Option<std::sync::Arc<dyn CharacterSource>>, ChatError> {
        let source = self
            .characters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        source
            .map(|s| {
                s.upgrade()
                    .ok_or_else(|| ChatError::Store("the characters are closing".to_owned()))
            })
            .transpose()
    }

    /// The person's characters and choices; none before a source is given.
    ///
    /// # Errors
    /// The source has closed, or cannot read them.
    pub fn book(&self) -> Result<Book, ChatError> {
        self.source()?
            .map_or_else(|| Ok(Book::default()), |s| s.book())
            .map_err(ChatError::Store)
    }

    /// What an agent is told when it starts to act as `c`: from the source, which knows its
    /// skills; with none given, as the character alone says.
    ///
    /// # Errors
    /// The source has closed, or cannot read the character's skills.
    pub(super) fn brief_of(&self, c: &Character) -> Result<String, ChatError> {
        self.source()?
            .map_or_else(
                || Ok(nightshift_domain::character::brief(c, &[])),
                |s| s.brief(c),
            )
            .map_err(ChatError::Store)
    }

    /// Look again at which character applies to each conversation, after a choice or a
    /// character changed. Nothing is recorded in a conversation until its next message.
    ///
    /// # Errors
    /// The characters cannot be read.
    pub fn refresh_characters(&self) -> Result<(), ChatError> {
        let book = self.book()?;
        for l in self.lock().values_mut() {
            l.stored.summary.character = Applied::of(l.stored.character(&book));
        }
        Ok(())
    }

    /// Choose `character` for this conversation alone; `None` follows the project's or the
    /// person's choice again. The character is not told to the agent until the next message.
    ///
    /// # Errors
    /// No such session, a character that is gone or retired, or a record that cannot be kept.
    pub fn choose_character(
        &self,
        id: &str,
        character: Option<String>,
    ) -> Result<Summary, ChatError> {
        let book = self.book()?;
        if let Some(c) = &character {
            book.usable(c).map_err(ChatError::Invalid)?;
        }
        let stored = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            l.stored.character = character;
            l.stored.summary.character = Applied::of(l.stored.character(&book));
            l.stored.clone()
        };
        self.save(&stored)?;
        Ok(stored.summary)
    }
}
