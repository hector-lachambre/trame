#!/usr/bin/env python3
"""Builds icons.svg from the official icon package of AWS.

Usage: import.py <folder of the unzipped package>
Download: https://aws.amazon.com/architecture/icons/
"""

import re
import sys
from pathlib import Path

HERE = Path(__file__).parent

# Services better known by their short name. The full name also works.
SHORT = {
    "api-gateway": "api-gateway",
    "certificate-manager": "acm",
    "elastic-block-store": "ebs",
    "elastic-compute-cloud": "ec2",
    "elastic-container-registry": "ecr",
    "elastic-container-service": "ecs",
    "elastic-kubernetes-service": "eks",
    "elastic-load-balancing": "elb",
    "identity-and-access-management": "iam",
    "identity-access-management": "iam",
    "key-management-service": "kms",
    "managed-streaming-for-apache-kafka": "msk",
    "managed-workflows-for-apache-airflow": "mwaa",
    "simple-email-service": "ses",
    "simple-notification-service": "sns",
    "simple-queue-service": "sqs",
    "simple-storage-service": "s3",
    "virtual-private-cloud": "vpc",
}


def kebab(name):
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def service(name):
    name = re.sub(r"^(amazon|aws)-", "", kebab(name))
    return SHORT.get(name, name)


def icon_name(path):
    """`Res_Amazon-Simple-Storage-Service_Bucket_48` becomes `s3-bucket`, a version for dark backgrounds ends with `@dark`."""
    head, *rest = [part.strip() for part in path.stem.split("_")[1:] if part not in ("48", "Light", "Dark")]
    name = "-".join([service(head), *(kebab(part) for part in rest)])
    return f"{name}@dark" if "_Dark" in path.stem else name


def symbol(name, path):
    svg = path.read_text()
    view_box = re.search(r'viewBox="([^"]+)"', svg)[1]
    body = svg[re.search(r"<svg[^>]*>", svg).end() : svg.rindex("</svg>")]
    body = re.sub(r"<title>.*?</title>|<!--.*?-->|<desc>.*?</desc>", "", body, flags=re.S)
    if "url(#" in body or "href=" in body:
        for identifier in set(re.findall(r'\bid="([^"]+)"', body)):
            if f"#{identifier}" in body:
                body = body.replace(f'"{identifier}"', f'"aws-{name}-{kebab(identifier)}"')
                body = body.replace(f"#{identifier}", f"#aws-{name}-{kebab(identifier)}")
    body = re.sub(r'\s(?!aws)id="(?!aws-)[^"]*"', "", body)
    body = re.sub(r"\s+", " ", re.sub(r">\s+<", "><", body)).strip()
    return f'<symbol id="{name}" viewBox="{view_box}">{body}</symbol>'


def main(package):
    sources = {}
    for path in sorted(package.glob("Architecture-Service-Icons*/*/48/*_48.svg")):
        sources.setdefault(icon_name(path), path)
    for path in sorted(package.glob("Resource-Icons*/**/*_48*.svg")):
        sources.setdefault(icon_name(path), path)
    for path in sorted(package.glob("Architecture-Group-Icons*/*_32.svg")):
        sources.setdefault("group-" + kebab(path.stem.removesuffix("_32")), path)
    sources["group-aws-cloud@dark"] = next(package.glob("Architecture-Group-Icons*/AWS-Cloud_32_Dark.svg"))
    sources["group-aws-cloud-logo-dark"] = next(package.glob("Architecture-Group-Icons*/AWS-Cloud-logo_32_Dark.svg"))
    symbols = [symbol(name, sources[name]) for name in sorted(sources)]
    (HERE / "icons.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg">\n' + "\n".join(symbols) + "\n</svg>\n"
    )
    print(len(symbols), "icons")


main(Path(sys.argv[1]))
