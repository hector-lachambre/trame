# Architecture diagrams

Services, stores and queues, what they send to each other, and the groups they belong to.

| Kind | Elements | Composition |
|---|---|---|
| `architecture` | `service`, `store`, `queue`, `person`, `external` | Groups as bands, wide elements above what they lead to, a `store` or a `queue` only when it saves several turns |

![Order processing](../../examples/order-processing.svg)

```
architecture "Order processing" [legend-dashed: "Asynchronous"]

person web "Web shop" [description: "Next.js"]

group platform "Commerce platform" {
  service gateway "API gateway" [description: "TLS, rate limits", icon: gateway]
  service order "Order service" [highlight, description: "validates and prices"]
  store orders [description: "PostgreSQL"]
  queue events "Order events" [description: "Kafka topic"]
  service billing [description: "invoices and refunds"]
  service shipping [description: "labels and tracking"]
}

external stripe [description: "card payments"]
external carrier "Carrier API"

web      ->  gateway           "HTTPS"
gateway  ->  order             "POST /orders"
order    ->  orders            "writes"
order    ..> events            "order.created"
events   ..> billing, shipping
billing  ->  stripe            "charge"
shipping ->  carrier           "book pickup"
```
