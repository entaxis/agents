//! A library writes a system of a package with a hyphen in its name, such as
//! `agentic-sdk`, with the hex form of that name. Only this file holds such names.
pub(crate) use agents::x_6167656e7469632d73646b5f436f6e766572736174696f6e53657373696f6e5f4e6577_ as conversation_new;

#[cfg(feature = "native")]
pub(crate) mod live {
    pub(crate) use crate::native::live::{
        x_6167656e7469632d73646b5f4e617469766553657373696f6e5f45787072_ as session_expr,
        x_6167656e7469632d73646b5f4e617469766553657373696f6e5f4c6574_ as session_let,
        x_6167656e7469632d73646b5f4e617469766553657373696f6e5f4e6577_ as session_new,
        x_6167656e7469632d73646b5f436f6e766572736174696f6e53657373696f6e_ as Conversation,
        x_6167656e7469632d73646b5f436f6e766572736174696f6e53657373696f6e5f4e6577_ as conversation_new,
    };
}
