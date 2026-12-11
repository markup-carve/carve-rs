//! One string convention for the closed option sets: `as_str`, `FromStr` and
//! `Display`, all three from one table of variants and their spellings.

/// `option_names!(Type, "optionName", Variant => "spelling", ...)`.
macro_rules! option_names {
    ($ty:ty, $option:literal, $($variant:ident => $name:literal),+ $(,)?) => {
        impl $ty {
            /// The spelling of the value in `data/options.json`.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }
        }

        impl std::str::FromStr for $ty {
            type Err = crate::api::Error;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($name => Ok(Self::$variant),)+
                    _ => Err(crate::api::Error::option(
                        $option,
                        format!("unknown value {value}"),
                    )),
                }
            }
        }

        impl std::fmt::Display for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

pub(crate) use option_names;
