# Sequence diagrams

The messages appear in the order of the source, and the participants in the order they are declared.

| Kind | Elements | Composition |
|---|---|---|
| `sequence` | `service`, `store`, `queue`, `person`, `external` | Messages from top to bottom, in the order of the source, with the fragments of UML |

![Password reset](../../examples/password-reset.svg)

```
sequence "Password reset"

person user "Account holder"
service app "Web application"
service accounts "Account service"
queue mail "Mail queue"

user -> app "ask for a new password"
app -> accounts "find the account"
opt "the account exists" {
  accounts -> accounts "create a one-time token"
  accounts ->> mail "queue the message"
}
accounts ..> app "accepted"
app ..> user "check your mailbox"

section "Opening the link" {
  user -> app "open the link"
  app -> accounts "verify the token"
  alt "the token is valid" {
    accounts ..> app "valid"
    app ..> user "choose a password"
  } else "it is more than 15 minutes old" {
    accounts ..> app "expired"
    app ..> user "ask for a new link"
  }
}
```

`->` is a call, `..>` its reply, and `->>` an asynchronous message, whose sender does not wait. A reply that answers no call is
reported as a warning.

`alt`, `opt` and `loop` are the combined fragments of UML, with their condition. They can be nested. `else` starts the next
case of an `alt`, and its condition is optional.

`section` holds a part of the exchange, under its title. When it starts far below the names of the participants, they are written
again under this title.
