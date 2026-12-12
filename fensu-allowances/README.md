# Crate code-line allowances

`fensu.toml` caps the code lines of a few large crates at their size on `main`. A pull request that grows one of those crates leaves the cap alone and adds a file here instead, named after its branch, such as `fensu-allowances/feat-load-privilege-check.toml`:

```toml
[[allowance]]
cap = "crates/sqlbuild-python/Cargo.toml"
lines = 26
reason = "The load privilege check and its refusal."
```

`cap` names the crate's `Cargo.toml`, as its override in `fensu.toml` does. `lines` must equal exactly how many code lines the change adds to that crate against the base branch, no more and no less. `make check-ci` measures the growth against where the branch left the base and says what to set.

Each pull request adds its own file, so pull requests that grow the same crate never edit the same line, and a merge group holding several of them gets the sum of their allowances. A merge group only needs its growth to stay within that sum, since a pull request in it may shrink the crate; each pull request's own check holds it to its exact growth.

`make fold-line-caps` adds every allowance to its cap in `fensu.toml` and deletes the files. Run it in an ordinary pull request once the allowances have landed on `main`.
