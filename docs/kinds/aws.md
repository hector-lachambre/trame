# AWS diagrams

In an `aws` diagram each service is its official icon with its name underneath, and the groups have their official frames:
`cloud`, `account`, `region`, `zone`, `vpc`, `public-subnet`, `private-subnet`, `security-group`, `auto-scaling-group`,
`instance`, `data-center`, `server`, plus `group` for anything else.

| Kind | Elements | Composition |
|---|---|---|
| `aws` | `service`, `person`, `external` | The conventions of the AWS architecture diagrams |

![Three-tier web application](../../examples/three-tier-web-application.svg)

The source is in [three-tier-web-application.trame](../../examples/three-tier-web-application.trame). A smaller one:

```
aws "Orders API"

person client [icon: aws/mobile-client]

region paris "Region eu-west-3" {
  service api "API Gateway" [icon: aws/api-gateway]
  service orders "DynamoDB" [icon: aws/dynamodb]
}

client -> api     "HTTPS"
api    -> orders
```
