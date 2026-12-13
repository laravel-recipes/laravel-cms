//! The emails the CMS sends.

use laravel::mail::Mailable;

/// A new comment: held ones go to the site's admin to moderate, and approved ones
/// to the author of the entry, as WordPress sends them.
#[derive(Mailable)]
#[mail(subject = "{subject}")]
pub struct CommentNotice {
    pub subject: String,
    pub held: bool,
    pub entry_title: String,
    pub entry_url: String,
    pub author: String,
    pub email: String,
    pub content: String,
    pub moderate_url: String,
}
