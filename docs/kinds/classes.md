# Class diagrams

A `classes` diagram shows the classes of a program, what they hold and how they are related, in the notation of UML.

| Kind | Elements | Composition |
|---|---|---|
| `classes` | `class`, `interface`, `enumeration` | Each parent above its children, which share one line up to it |

![Geometric shapes](../../examples/geometric-shapes.svg)

```
classes "Payment methods"

interface PaymentMethod {
  + authorize(amount: Money): Authorization
}

class Payment [highlight] {
  - id: UUID
  - status: PaymentStatus
  + capture()
}

class Account [abstract] {
  # owner: Customer
  + balance(): Money [abstract]
}

class Wallet [extends: Account, implements: PaymentMethod] {
  + topUp(amount: Money)
}

enumeration PaymentStatus {
  pending
  captured
}

Payment 1 -- 1..* PaymentLine "lines" [composition]
Payment 0..* -- 1 PaymentStatus
Payment ..> PaymentMethod

class PaymentLine
```

The full sources of [this drawing](../../examples/geometric-shapes.trame), of [payment methods](../../examples/payment-methods.trame) and of
[a deeper hierarchy](../../examples/notification-delivery.trame) are in the examples.

The name of a class is drawn as it is written, capitals included, and has no other title.

Each line of a class is a member, with its visibility if you want to show it: `+` public, `-` private, `#` protected, `~`
package.

| Member | Meaning |
|---|---|
| `- amount: Money` | An attribute. The type is optional |
| `+ refund(amount: Money): Receipt` | An operation: the parentheses tell it from an attribute |
| `+ area(): Float [abstract]` | An operation that the children define, in an abstract class or in an interface |
| `pending` | One value of an `enumeration`, alone on its line |

Between the braces of a class, `# origin: Point` is a protected member: a `#`, one space, then a name, alone or before its
parentheses or its type. Any other `#` starts a comment, `# several words` and `## name` included.

| Relation | Meaning |
|---|---|
| `class Circle [extends: Shape]` | Inheritance. A class extends a single one, an interface can extend several |
| `class Card [implements: Payable, Printable]` | The interfaces that a class implements |
| `Order 1 -- 0..* Line "lines"` | An association. How many take part is optional: `1`, `*`, `0..1`, `2..5` |
| `Order 1 -- 1..* Line [composition]` | The class on the left holds the other one, which does not live without it |
| `Drawing -- Shape [aggregation]` | The class on the left gathers the others, which live without it |
| `Order -> Customer "buyer"` | An association that is only known from the left |
| `Report ..> Printer "prints on"` | A dependency, with its name |

The text of an association is the role of the class on the right, and is written next to it. A class is not related to itself:
an attribute such as `- parent: Category` says it.
