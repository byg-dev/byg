# Google Protobuf definitions

`annotations.bin` is a FileDescriptorSet generated from 17 unmodified definitions in [googleapis/googleapis at 376e6be3](https://github.com/googleapis/googleapis/tree/376e6be375320fe2b5c3539e2de10752406fff4b). Copyright Google LLC. Distributed under [Apache 2.0](../../LICENSE). The source list and hashes are in [sources.sha256](sources.sha256). The Rust bootstrap embeds the descriptors. End users need no registry or network access for these imports.

To reproduce the file from this directory with protoc 36.1, run the following in a POSIX shell.

```sh
set -eu
dest=$PWD
work=$(mktemp -d)
cd "$work"
rev=376e6be375320fe2b5c3539e2de10752406fff4b
while read -r hash file; do
    mkdir -p "$(dirname "$file")"
    curl -fsSL "https://raw.githubusercontent.com/googleapis/googleapis/$rev/$file" -o "$file"
done < "$dest/sources.sha256"
shasum -a 256 -c "$dest/sources.sha256"
protoc -I . --descriptor_set_out=annotations.bin $(awk '{print $2}' "$dest/sources.sha256")
cmp annotations.bin "$dest/annotations.bin"
```

The expected SHA-256 is `676029352e8398040a28462c89a502fb74c4708c491cbd516c8c56bcd71625b8`. Well-known Protobuf types come from the locked protox toolchain.
