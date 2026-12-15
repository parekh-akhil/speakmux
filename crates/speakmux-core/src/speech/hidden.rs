use std::fmt;

/// Text a user wrote, for the `Debug` output of a type that holds it: only
/// its length in bytes is printed, such as `12 bytes`, never the text.
#[derive(Clone, Copy)]
pub struct LengthOnly<'a>(pub &'a str);

impl fmt::Debug for LengthOnly<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} bytes", self.0.len())
    }
}
