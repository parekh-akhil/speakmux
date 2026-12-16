//! The `section!` macro, which declares a section of the file: a full type
//! with its defaults and an override type with every field optional.

/// Declares a section: the full type with its defaults, the override
/// type with every field optional, `with`, which merges the two, and the
/// lists of fields that a report on a configuration prints.
macro_rules! section {
    (
        $(#[$config_doc:meta])*
        $config:ident,
        $(#[$over_doc:meta])*
        $over:ident {
            $(
                $(#[$field_doc:meta])*
                $field:ident: $ty:ty = $default:expr,
            )+
        }
    ) => {
        $(#[$config_doc])*
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct $config {
            $(
                $(#[$field_doc])*
                pub $field: $ty,
            )+
        }

        impl Default for $config {
            fn default() -> Self {
                Self { $( $field: $default, )+ }
            }
        }

        impl $config {
            /// This value with every field that `over` sets replaced.
            #[must_use]
            pub fn with(&self, over: &$over) -> Self {
                Self { $( $field: over.$field.unwrap_or(self.$field), )+ }
            }

            /// Every field in the order of the declaration: its name as the
            /// file writes it, and its value as the file would write it. A
            /// fraction keeps its point: 1.0 reads `1.0`, not `1`.
            #[must_use]
            pub fn fields(&self) -> Vec<(&'static str, String)> {
                // The `Debug` form of a switch, a whole number and a
                // fraction is the form a TOML file writes.
                vec![ $( (stringify!($field), format!("{:?}", self.$field)), )+ ]
            }
        }

        $(#[$over_doc])*
        #[derive(Debug, Clone, Copy, Default, PartialEq)]
        pub struct $over {
            $(
                #[doc = concat!(
                    "Replaces [`", stringify!($config), "::", stringify!($field),
                    "`] when set."
                )]
                pub $field: Option<$ty>,
            )+
        }

        impl $over {
            /// The names of the fields the table sets, as the file writes
            /// them, in the order of the declaration.
            #[must_use]
            pub fn set(&self) -> Vec<&'static str> {
                [ $( self.$field.map(|_| stringify!($field)), )+ ]
                    .into_iter()
                    .flatten()
                    .collect()
            }
        }
    };
}
