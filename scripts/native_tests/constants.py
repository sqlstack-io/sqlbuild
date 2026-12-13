"""The native tests' PostgreSQL image, and the variable saying it checks passwords."""

POSTGRES_IMAGE: str = (
    "postgres:17.6-alpine3.22@"
    "sha256:ef257d85f76e48da1c64832459b59fcaba1a4dac97bf5d7450c77753542eee94"
)
PASSWORDS_CHECKED_VARIABLE: str = "SQLBUILD_TEST_POSTGRES_CHECKS_PASSWORDS"
