# Remote file paths built by an expression

`orders_from_bucket` and `orders_from_web` build an S3 and an HTTPS path with `format` and `concat`.
Those paths read the same from any folder, so compile accepts them without `P030`. Compile only:
building them needs the network.
