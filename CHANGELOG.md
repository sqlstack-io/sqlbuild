# Changelog

## [0.432.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.431.0...v0.432.0) (2027-01-02)


### Features

* **ui:** draw clone and janitor plans with DagNet 0.50.0's shared plan view ([#2943](https://github.com/sqlstack-io/sqlbuild/issues/2943)) ([ea9863d](https://github.com/sqlstack-io/sqlbuild/commit/ea9863d74375da71b1bba859c0406771f5c3d3af))

## [0.431.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.430.0...v0.431.0) (2027-01-02)


### ⚠ BREAKING CHANGES

* run no configurable Rule until [rules] select names it ([#2939](https://github.com/sqlstack-io/sqlbuild/issues/2939))
* apply the server's cli_session_minutes to CLI sessions ([#2944](https://github.com/sqlstack-io/sqlbuild/issues/2944))

### Features

* run no configurable Rule until [rules] select names it ([#2939](https://github.com/sqlstack-io/sqlbuild/issues/2939)) ([1d60414](https://github.com/sqlstack-io/sqlbuild/commit/1d604147ff76e9bb27e9f95b3512272dfd45fb54))


### Bug Fixes

* apply the server's cli_session_minutes to CLI sessions ([#2944](https://github.com/sqlstack-io/sqlbuild/issues/2944)) ([b8fc1c5](https://github.com/sqlstack-io/sqlbuild/commit/b8fc1c55e0509a1404644a2e7b5b7ef82a597bc5))
* **ui:** share one change-feed stream among tabs and keep hidden tabs from reading ([#2949](https://github.com/sqlstack-io/sqlbuild/issues/2949)) ([1d66064](https://github.com/sqlstack-io/sqlbuild/commit/1d66064e1188a48da8c253330a4f6e765d4d9179))

## [0.430.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.429.0...v0.430.0) (2027-01-02)


### ⚠ BREAKING CHANGES

* sqb plan exits 1 when a ClickHouse replace sink can't drop a column its model no longer has.

### Features

* show what ClickHouse replace sinks drop at plan time, on SQLLoad 0.129.0 ([#2936](https://github.com/sqlstack-io/sqlbuild/issues/2936)) ([31533f3](https://github.com/sqlstack-io/sqlbuild/commit/31533f362393f43c40041e22cc1f50d56ff201ea))

## [0.429.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.428.0...v0.429.0) (2027-01-02)


### Features

* build on SQLBabel 0.178.0 ([#2937](https://github.com/sqlstack-io/sqlbuild/issues/2937)) ([bca1cbd](https://github.com/sqlstack-io/sqlbuild/commit/bca1cbdfa39a41579418c8cafa9b3c9911484883))

## [0.428.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.427.0...v0.428.0) (2027-01-02)


### ⚠ BREAKING CHANGES

* pin DagNet 0.46.0 and write a job's container limits as [container_limits] ([#2935](https://github.com/sqlstack-io/sqlbuild/issues/2935))

### Features

* pin DagNet 0.46.0 and write a job's container limits as [container_limits] ([#2935](https://github.com/sqlstack-io/sqlbuild/issues/2935)) ([d78e71e](https://github.com/sqlstack-io/sqlbuild/commit/d78e71eed406bd67149ca7a4e0f8de08d73feb6a))


### Bug Fixes

* defer reads of sources a load fills ([#2934](https://github.com/sqlstack-io/sqlbuild/issues/2934)) ([dbe0b32](https://github.com/sqlstack-io/sqlbuild/commit/dbe0b325231939b9a99f80f65ec8398bf9075dc8))

## [0.427.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.426.0...v0.427.0) (2027-01-01)


### ⚠ BREAKING CHANGES

* pin DagNet 0.45.5, rename job pools to job concurrency limits and serve locations with location-worker ([#2931](https://github.com/sqlstack-io/sqlbuild/issues/2931))

### Features

* pin DagNet 0.45.5, rename job pools to job concurrency limits and serve locations with location-worker ([#2931](https://github.com/sqlstack-io/sqlbuild/issues/2931)) ([8882926](https://github.com/sqlstack-io/sqlbuild/commit/8882926054928327906da8ce240e5d065f16d0d5))

## [0.426.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.425.0...v0.426.0) (2027-01-01)


### Features

* build on SQLBabel 0.177.0 ([#2894](https://github.com/sqlstack-io/sqlbuild/issues/2894)) ([44526d7](https://github.com/sqlstack-io/sqlbuild/commit/44526d70b81a9cfb7fc4a64d495d888d5c601620))

## [0.425.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.424.5...v0.425.0) (2027-01-01)


### Features

* split project configuration into a folder and list several loads per sources file ([#2925](https://github.com/sqlstack-io/sqlbuild/issues/2925)) ([2c76d48](https://github.com/sqlstack-io/sqlbuild/commit/2c76d4857a8112bf86dc3e9afa848114bcec77c2))


### Bug Fixes

* keep PostgreSQL reads working after a dropped read's transaction start ([#2929](https://github.com/sqlstack-io/sqlbuild/issues/2929)) ([7d15a05](https://github.com/sqlstack-io/sqlbuild/commit/7d15a056eb611b443c3b02a70207f4660b14d52c))


### Performance Improvements

* read native compiler records without Python projections ([#2927](https://github.com/sqlstack-io/sqlbuild/issues/2927)) ([c70d2b2](https://github.com/sqlstack-io/sqlbuild/commit/c70d2b29006e71338c50a631a5a03529edff8d28))

## [0.424.5](https://github.com/sqlstack-io/sqlbuild/compare/v0.424.4...v0.424.5) (2027-01-01)


### Performance Improvements

* prepare SQL test queries and reuse rendered CTE scans ([#2923](https://github.com/sqlstack-io/sqlbuild/issues/2923)) ([4fab76c](https://github.com/sqlstack-io/sqlbuild/commit/4fab76c663b32ea1f1e9c2029e284710d6bef18c))

## [0.424.4](https://github.com/sqlstack-io/sqlbuild/compare/v0.424.3...v0.424.4) (2027-01-01)


### Performance Improvements

* reuse semantic inputs and overlap reference checks with binding ([#2920](https://github.com/sqlstack-io/sqlbuild/issues/2920)) ([886ae94](https://github.com/sqlstack-io/sqlbuild/commit/886ae9406890c95441d3901eeccd207e728541ab))

## [0.424.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.424.2...v0.424.3) (2027-01-01)


### Performance Improvements

* prepare pure SQL macro expansions on compile workers ([#2916](https://github.com/sqlstack-io/sqlbuild/issues/2916)) ([838b4b6](https://github.com/sqlstack-io/sqlbuild/commit/838b4b63ec25eb09811af16f6fda53f19e52dfb7))

## [0.424.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.424.1...v0.424.2) (2026-12-31)


### Bug Fixes

* load every row on Snowflake when a cursor input is built in the same run ([#2919](https://github.com/sqlstack-io/sqlbuild/issues/2919)) ([3fd0a3e](https://github.com/sqlstack-io/sqlbuild/commit/3fd0a3e4e79a5819088f0b0343185584acb46f80))

## [0.424.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.424.0...v0.424.1) (2026-12-31)


### Bug Fixes

* load the newest day for DATE cursors at sub-day grain on Snowflake ([#2915](https://github.com/sqlstack-io/sqlbuild/issues/2915)) ([07d7f3c](https://github.com/sqlstack-io/sqlbuild/commit/07d7f3cc79d4117514d593ad3fcf8d30efa587c9))

## [0.424.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.423.0...v0.424.0) (2026-12-31)


### Features

* run loads on SQLLoad 0.126.0, with [settings] on_sub_millisecond ([#2910](https://github.com/sqlstack-io/sqlbuild/issues/2910)) ([3a356bf](https://github.com/sqlstack-io/sqlbuild/commit/3a356bf5fc04c8180ea9c02a0ba1357a65b305c6))


### Performance Improvements

* avoid repeated discovery and analysis work and parallelize artifact checks ([#2912](https://github.com/sqlstack-io/sqlbuild/issues/2912)) ([aef235b](https://github.com/sqlstack-io/sqlbuild/commit/aef235bec0e577a3cd1ffb77087053b246b9f6ca))

## [0.423.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.422.0...v0.423.0) (2026-12-31)


### ⚠ BREAKING CHANGES

* use DagNet 0.42.1 and its shared project rules ([#2905](https://github.com/sqlstack-io/sqlbuild/issues/2905))

### Bug Fixes

* use DagNet 0.42.1 and its shared project rules ([#2905](https://github.com/sqlstack-io/sqlbuild/issues/2905)) ([489d2df](https://github.com/sqlstack-io/sqlbuild/commit/489d2dfd57a898187f555b8fb8838275a4bb8e76))


### Performance Improvements

* reuse compile results across SQL model set changes ([#2906](https://github.com/sqlstack-io/sqlbuild/issues/2906)) ([9ae4ff6](https://github.com/sqlstack-io/sqlbuild/commit/9ae4ff68f7e34b619f7811f52a2a414740f115ce))

## [0.422.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.421.0...v0.422.0) (2026-12-31)


### ⚠ BREAKING CHANGES

* resolve relative file paths in DuckDB SQL from the project folder ([#2897](https://github.com/sqlstack-io/sqlbuild/issues/2897))

### Features

* renew watched calendar schedules across outages and restarts ([#2899](https://github.com/sqlstack-io/sqlbuild/issues/2899)) ([f187933](https://github.com/sqlstack-io/sqlbuild/commit/f1879335b6a4cb291c615e35848c1c6c446c0124))
* run loads on SQLLoad 0.125.0 ([#2898](https://github.com/sqlstack-io/sqlbuild/issues/2898)) ([52408d3](https://github.com/sqlstack-io/sqlbuild/commit/52408d39cbae1a8401b8cf1e3b641776a979e608))
* run loads on SQLLoad 0.125.1 ([#2901](https://github.com/sqlstack-io/sqlbuild/issues/2901)) ([d504b86](https://github.com/sqlstack-io/sqlbuild/commit/d504b86aa4b603bf46d31cfe6664fe7e227d44d6))


### Bug Fixes

* find file paths in nested DuckDB calls in linear time ([#2902](https://github.com/sqlstack-io/sqlbuild/issues/2902)) ([de6476d](https://github.com/sqlstack-io/sqlbuild/commit/de6476dc9a97792db7fb2e61b39c3a946eb33b74))
* resolve relative file paths in DuckDB SQL from the project folder ([#2897](https://github.com/sqlstack-io/sqlbuild/issues/2897)) ([f23c2b2](https://github.com/sqlstack-io/sqlbuild/commit/f23c2b277464f4ab21fe3f0e3e3fb2f6a063bfbd))


### Performance Improvements

* reuse SQL macro work and recheck custom Rules on edits ([#2893](https://github.com/sqlstack-io/sqlbuild/issues/2893)) ([545e059](https://github.com/sqlstack-io/sqlbuild/commit/545e05942be661ed9ab37728086ab9c8cfb64e59))
* reuse SQL parse facts and verified compile artifact stamps ([#2896](https://github.com/sqlstack-io/sqlbuild/issues/2896)) ([7f49a93](https://github.com/sqlstack-io/sqlbuild/commit/7f49a93f3a45e2983d99a1b51cf6eb4b00655f8c))

## [0.421.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.420.0...v0.421.0) (2026-12-31)


### ⚠ BREAKING CHANGES

* pin DagNet 0.40.5 and read the runs list from one page read ([#2890](https://github.com/sqlstack-io/sqlbuild/issues/2890))

### Features

* pin DagNet 0.40.5 and read the runs list from one page read ([#2890](https://github.com/sqlstack-io/sqlbuild/issues/2890)) ([5d2bda8](https://github.com/sqlstack-io/sqlbuild/commit/5d2bda8d7772783881e98f62586172e9bb2a1ae6))


### Performance Improvements

* reuse provider discovery and skip execution identities on SQL edits ([#2888](https://github.com/sqlstack-io/sqlbuild/issues/2888)) ([35dbd53](https://github.com/sqlstack-io/sqlbuild/commit/35dbd5339a60bf3cc67d845e28a8f0e25fe6ac46))

## [0.420.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.419.2...v0.420.0) (2026-12-30)


### ⚠ BREAKING CHANGES

* run loads on SQLLoad 0.124.0 ([#2886](https://github.com/sqlstack-io/sqlbuild/issues/2886))

### Features

* run loads on SQLLoad 0.124.0 ([#2886](https://github.com/sqlstack-io/sqlbuild/issues/2886)) ([612df66](https://github.com/sqlstack-io/sqlbuild/commit/612df66856de8f52e6cf645f38228e6a5cc35d1c))


### Bug Fixes

* restore local declarations for tests linted after SQL edits ([#2885](https://github.com/sqlstack-io/sqlbuild/issues/2885)) ([b8b8d92](https://github.com/sqlstack-io/sqlbuild/commit/b8b8d92538b1fe4dd64f282642034ced9d954bbe))

## [0.419.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.419.1...v0.419.2) (2026-12-30)


### Bug Fixes

* expand project variables in constants and SQL macros and check named strings at their source ([#2881](https://github.com/sqlstack-io/sqlbuild/issues/2881)) ([499be97](https://github.com/sqlstack-io/sqlbuild/commit/499be97dce90b57dd49386b52fc9f3959a755086))
* write $${...} as a literal ${...} in expanded config values ([#2884](https://github.com/sqlstack-io/sqlbuild/issues/2884)) ([2a5c3bc](https://github.com/sqlstack-io/sqlbuild/commit/2a5c3bc0c7a3400b95e5c35beba554f7aa53661d))


### Performance Improvements

* read each check's newest results through the binding index ([#2883](https://github.com/sqlstack-io/sqlbuild/issues/2883)) ([3454790](https://github.com/sqlstack-io/sqlbuild/commit/3454790d49e19aa10c0869c65d7bfcf3f72c4596))

## [0.419.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.419.0...v0.419.1) (2026-12-30)


### Bug Fixes

* analyse a loaded logical array as the type SQLLoad creates ([#2878](https://github.com/sqlstack-io/sqlbuild/issues/2878)) ([980303a](https://github.com/sqlstack-io/sqlbuild/commit/980303a5edf2cb14d476a20ba44116ffef574ef3))
* write column comments a model's inferred columns leave out ([#2880](https://github.com/sqlstack-io/sqlbuild/issues/2880)) ([77e6649](https://github.com/sqlstack-io/sqlbuild/commit/77e6649103dab1a25f351765c9bc22d2d122bd41))


### Performance Improvements

* index location health reports by kind and time ([#2877](https://github.com/sqlstack-io/sqlbuild/issues/2877)) ([1610fb3](https://github.com/sqlstack-io/sqlbuild/commit/1610fb3c05e5b2a07cd80510ddf62e75dcb170f3))
* read each run's stored request once when listing runs ([#2876](https://github.com/sqlstack-io/sqlbuild/issues/2876)) ([f8eb311](https://github.com/sqlstack-io/sqlbuild/commit/f8eb311615b425e6ee2fd747996c72a794ee0dd4))

## [0.419.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.418.0...v0.419.0) (2026-12-30)


### Features

* run loads on SQLLoad 0.123.4 ([#2874](https://github.com/sqlstack-io/sqlbuild/issues/2874)) ([3371a86](https://github.com/sqlstack-io/sqlbuild/commit/3371a8636a6c3a621690e6020511432aa8b28869))


### Bug Fixes

* pin DagNet 0.38.1 with core migrations 41 and 42 ([#2873](https://github.com/sqlstack-io/sqlbuild/issues/2873)) ([754a117](https://github.com/sqlstack-io/sqlbuild/commit/754a117951987ab32792833f02eb94249d1174e6))

## [0.418.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.417.6...v0.418.0) (2026-12-30)


### Features

* build on SQLBabel 0.171.1 ([#2868](https://github.com/sqlstack-io/sqlbuild/issues/2868)) ([9fbb332](https://github.com/sqlstack-io/sqlbuild/commit/9fbb3324bfca3295e860547c0b05b485bc7ee398))


### Bug Fixes

* on Status, the health banner names a degraded part without a link back to Status ([3ad0fac](https://github.com/sqlstack-io/sqlbuild/commit/3ad0faccb73fd13f187465bf25b03c617665d8ee))


### Dependencies

* SQLBuild now uses DagNet 0.33.1, which keeps concurrent catalog reads on one catalog build while a location republishes ([3ad0fac](https://github.com/sqlstack-io/sqlbuild/commit/3ad0faccb73fd13f187465bf25b03c617665d8ee))

## [0.417.6](https://github.com/sqlstack-io/sqlbuild/compare/v0.417.5...v0.417.6) (2026-12-29)


### Bug Fixes

* show only the context the Status bar has ([#2867](https://github.com/sqlstack-io/sqlbuild/issues/2867)) ([e521bfb](https://github.com/sqlstack-io/sqlbuild/commit/e521bfb02ce9870fc8dd78f567ae0f0a2d97c0ce))

## [0.417.5](https://github.com/sqlstack-io/sqlbuild/compare/v0.417.4...v0.417.5) (2026-12-29)


### Performance Improvements

* count the sidebar's numbers on the server ([#2864](https://github.com/sqlstack-io/sqlbuild/issues/2864)) ([2a177f7](https://github.com/sqlstack-io/sqlbuild/commit/2a177f7bb08cff1cf37010dfda115ed3a4fc56c0))


### Dependencies

* SQLBuild now uses DagNet 0.32.1, and store migration 40 is applied at start, after which an older sqb refuses that store ([7e79640](https://github.com/sqlstack-io/sqlbuild/commit/7e79640c1763dc1e81919af5014e9530d20d45e2))

## [0.417.4](https://github.com/sqlstack-io/sqlbuild/compare/v0.417.3...v0.417.4) (2026-12-29)


### Bug Fixes

* **load:** wait for load sessions to close before a command returns ([#2859](https://github.com/sqlstack-io/sqlbuild/issues/2859)) ([f91ff84](https://github.com/sqlstack-io/sqlbuild/commit/f91ff84baa7dbbaab6ff680957e4cbfc8a2c2a7c))

## [0.417.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.417.2...v0.417.3) (2026-12-29)


### Bug Fixes

* report a finished server run's ending when its worker's own ending never arrived ([#2858](https://github.com/sqlstack-io/sqlbuild/issues/2858)) ([c9b9a9f](https://github.com/sqlstack-io/sqlbuild/commit/c9b9a9fed63b9b7788c7940350e908d1d9cd1ed8))

## [0.417.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.417.1...v0.417.2) (2026-12-29)


### Bug Fixes

* compile DuckDB date comparisons and date_add on SQLBabel 0.170.0 ([#2854](https://github.com/sqlstack-io/sqlbuild/issues/2854)) ([0a46c7b](https://github.com/sqlstack-io/sqlbuild/commit/0a46c7b0f9ab93334477bc610da68936723194ce))

## [0.417.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.417.0...v0.417.1) (2026-12-28)


### Bug Fixes

* record a failed build's cause and a server run's command in Recall ([#2850](https://github.com/sqlstack-io/sqlbuild/issues/2850)) ([c98c917](https://github.com/sqlstack-io/sqlbuild/commit/c98c91789f652d4220550d2916493b71c9d806f6))

## [0.417.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.416.2...v0.417.0) (2026-12-28)


### Features

* sign in to a plain-HTTP server when both sides consent ([#2841](https://github.com/sqlstack-io/sqlbuild/issues/2841)) ([83b26f6](https://github.com/sqlstack-io/sqlbuild/commit/83b26f622c6d23db5532ddf28e64e91555cbfbd7))

## [0.416.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.416.1...v0.416.2) (2026-12-28)


### Bug Fixes

* list unsynced state tables as unknown in a janitor plan from the copy ([#2845](https://github.com/sqlstack-io/sqlbuild/issues/2845)) ([229e1a2](https://github.com/sqlstack-io/sqlbuild/commit/229e1a231287c34cc5850faea5c8107fc8aebea4))
* read source files in folders below sql/sources ([#2847](https://github.com/sqlstack-io/sqlbuild/issues/2847)) ([d0a3ccc](https://github.com/sqlstack-io/sqlbuild/commit/d0a3ccce7bd57422a7a8b4a2cbb42ed43f34f999))

## [0.416.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.416.0...v0.416.1) (2026-12-28)


### Bug Fixes

* keep the cursor_start floor on full refreshes and when it rises past an exclusive append's last row. A floored full refresh now applies future-cursor safety as a first build does. ([7e1b0d9](https://github.com/sqlstack-io/sqlbuild/commit/7e1b0d98ce02a1bdddb95aa2069858c0f358c55e))

## [0.416.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.415.2...v0.416.0) (2026-12-28)


### Features

* run a project's SQL functions in local unit tests on SQLBabel 0.165.0 ([#2830](https://github.com/sqlstack-io/sqlbuild/issues/2830)) ([015437d](https://github.com/sqlstack-io/sqlbuild/commit/015437dce71f59b4d75ba7fb944067131a6c3e2b))


### Bug Fixes

* compare SQL Server text types as one type in contracts ([#2839](https://github.com/sqlstack-io/sqlbuild/issues/2839)) ([03d4268](https://github.com/sqlstack-io/sqlbuild/commit/03d426815d6bd72766403dc19b981e3ffd46ab0f))
* keep retention deletes indexed at history scale ([#2833](https://github.com/sqlstack-io/sqlbuild/issues/2833)) ([657b27d](https://github.com/sqlstack-io/sqlbuild/commit/657b27d5da63c8caeff05bda47ace38c5bb3a935))
* keep the last passing compile when analysis finds errors ([#2824](https://github.com/sqlstack-io/sqlbuild/issues/2824)) ([6e0d26f](https://github.com/sqlstack-io/sqlbuild/commit/6e0d26fc2277a8011851aeea1f2d5a81abd92153))

## [0.415.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.415.1...v0.415.2) (2026-12-28)


### Bug Fixes

* delete expired platform events through an index ([#2826](https://github.com/sqlstack-io/sqlbuild/issues/2826)) ([cd86bf6](https://github.com/sqlstack-io/sqlbuild/commit/cd86bf66c27c9b306d1dd0dd0ba7da7d564db919))

## [0.415.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.415.0...v0.415.1) (2026-12-27)


### Bug Fixes

* read a cursor bound written with a UTC offset as its UTC instant ([#2827](https://github.com/sqlstack-io/sqlbuild/issues/2827)) ([bee7dcf](https://github.com/sqlstack-io/sqlbuild/commit/bee7dcf1e5cc1157a14f2d4a6f4048296a64679e))

## [0.415.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.414.0...v0.415.0) (2026-12-27)


### ⚠ BREAKING CHANGES

* `sqb plan`, `sqb build`, `sqb preview`, `sqb load` and `sqb review` now stop on the model contract errors `sqb compile` reports, and a code location refuses to load a project with one

### Bug Fixes

* `sqb plan`, `sqb build`, `sqb preview`, `sqb load` and `sqb review` now stop on the model contract errors `sqb compile` reports, and a code location refuses to load a project with one ([1040668](https://github.com/sqlstack-io/sqlbuild/commit/1040668c17349f28fba22c39defc0a80c0821c59))
* on PostgreSQL, `TEXT` and a `VARCHAR` without a length are one type in contract checks ([1040668](https://github.com/sqlstack-io/sqlbuild/commit/1040668c17349f28fba22c39defc0a80c0821c59))
* on SQLite, a declared integer type matches any integer type the query produces ([1040668](https://github.com/sqlstack-io/sqlbuild/commit/1040668c17349f28fba22c39defc0a80c0821c59))

## [0.414.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.413.1...v0.414.0) (2026-12-27)


### ⚠ BREAKING CHANGES

* refuse severity and run_scope in a generic audit's own header ([#2816](https://github.com/sqlstack-io/sqlbuild/issues/2816))

### Bug Fixes

* refuse severity and run_scope in a generic audit's own header ([#2816](https://github.com/sqlstack-io/sqlbuild/issues/2816)) ([72b7d4b](https://github.com/sqlstack-io/sqlbuild/commit/72b7d4b17e1ad564488580079aadac0b68788bac))

## [0.413.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.413.0...v0.413.1) (2026-12-27)


### Bug Fixes

* build on SQLBabel 0.161.0 ([#2811](https://github.com/sqlstack-io/sqlbuild/issues/2811)) ([14ec43b](https://github.com/sqlstack-io/sqlbuild/commit/14ec43b0c4cb28954d248e39bc815b3f1a8a6cd4))
* report macros defined inside top-level blocks instead of crashing ([#2810](https://github.com/sqlstack-io/sqlbuild/issues/2810)) ([f3c3cc0](https://github.com/sqlstack-io/sqlbuild/commit/f3c3cc0019934aff334110f3d002a3b5b6df28b1))

## [0.413.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.412.3...v0.413.0) (2026-12-27)


### Features

* plan janitor commands from the synced warehouse copy ([#2803](https://github.com/sqlstack-io/sqlbuild/issues/2803)) ([0136364](https://github.com/sqlstack-io/sqlbuild/commit/0136364a6143534fbac8abba7694bf4c65541fcd))


### Bug Fixes

* keep running the other local tests when SQLBabel panics on one ([#2806](https://github.com/sqlstack-io/sqlbuild/issues/2806)) ([e76fc63](https://github.com/sqlstack-io/sqlbuild/commit/e76fc63ad0ef89cf013edcbe889e3f6def3fe791))
* remove a code location's plan copy files once their process stops; the one plan copy file per location and target that earlier versions left in the temp directory, named without a process ID, is safe to delete once no earlier sqb runs on that machine ([d9c24ef](https://github.com/sqlstack-io/sqlbuild/commit/d9c24effa034bc463d483e6fe815f080ce545115))

## [0.412.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.412.2...v0.412.3) (2026-12-26)


### Bug Fixes

* build on SQLBabel 0.160.0 ([#2802](https://github.com/sqlstack-io/sqlbuild/issues/2802)) ([ea8791e](https://github.com/sqlstack-io/sqlbuild/commit/ea8791e2fe7e7d5545e722fb969ea2a03b9ede2b))

## [0.412.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.412.1...v0.412.2) (2026-12-26)


### Bug Fixes

* keep finished Python steps succeeded when a cancel outlasts their result write ([#2799](https://github.com/sqlstack-io/sqlbuild/issues/2799)) ([5a99e44](https://github.com/sqlstack-io/sqlbuild/commit/5a99e440fe2c35ca81030fc973ef83f185d26d42))
* plan --changed previews from the history the plan copy holds ([#2796](https://github.com/sqlstack-io/sqlbuild/issues/2796)) ([4d1e552](https://github.com/sqlstack-io/sqlbuild/commit/4d1e5527186de8f5b82a3e14d552f07a62c15fda))

## [0.412.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.412.0...v0.412.1) (2026-12-26)


### Bug Fixes

* keep following a run whose output can't be read ([#2797](https://github.com/sqlstack-io/sqlbuild/issues/2797)) ([31d4c75](https://github.com/sqlstack-io/sqlbuild/commit/31d4c75f58d52268c1508a9f1faede6174da7eb4))
* plan a clone from the synced copy ([#2795](https://github.com/sqlstack-io/sqlbuild/issues/2795)) ([3e89fea](https://github.com/sqlstack-io/sqlbuild/commit/3e89fea10c91910a549760f4889501913261a547))

## [0.412.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.411.1...v0.412.0) (2026-12-26)


### Features

* write worker Recall to a ClickHouse store while runs run ([#2792](https://github.com/sqlstack-io/sqlbuild/issues/2792)) ([e93c2b6](https://github.com/sqlstack-io/sqlbuild/commit/e93c2b6834e6877d090b674ba8cbb506748dd8ef))


### Bug Fixes

* record the audit gate when an incremental model has no input rows ([#2794](https://github.com/sqlstack-io/sqlbuild/issues/2794)) ([f5c130b](https://github.com/sqlstack-io/sqlbuild/commit/f5c130b2a3b63a115715b4eeb1ddbeca3795c2c9))

## [0.411.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.411.0...v0.411.1) (2026-12-26)


### Bug Fixes

* let --since compile a merge base whose macros read inferred columns ([#2791](https://github.com/sqlstack-io/sqlbuild/issues/2791)) ([314fcb8](https://github.com/sqlstack-io/sqlbuild/commit/314fcb8225d85a2ba82fc9e2be4cba2e213384b8))
* rerun a model's checks under --changed when an attached audit changes ([#2789](https://github.com/sqlstack-io/sqlbuild/issues/2789)) ([a351705](https://github.com/sqlstack-io/sqlbuild/commit/a351705971a6ac47c291fd950b182b08f11e0e03))

## [0.411.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.410.2...v0.411.0) (2026-12-26)


### ⚠ BREAKING CHANGES

* quote derived names of quoted model aliases, and refuse aliases BigQuery and Databricks cannot hold ([#2787](https://github.com/sqlstack-io/sqlbuild/issues/2787))

### Bug Fixes

* quote derived names of quoted model aliases, and refuse aliases BigQuery and Databricks cannot hold ([#2787](https://github.com/sqlstack-io/sqlbuild/issues/2787)) ([907506a](https://github.com/sqlstack-io/sqlbuild/commit/907506a985224caec99058df1fd41aff38ad2c16))

## [0.410.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.410.1...v0.410.2) (2026-12-26)


### Bug Fixes

* quote reserved-word model names in rendered relation names ([#2783](https://github.com/sqlstack-io/sqlbuild/issues/2783)) ([dabc130](https://github.com/sqlstack-io/sqlbuild/commit/dabc1301a25301f93c47fa585d26cd1b102fa335))

## [0.410.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.410.0...v0.410.1) (2026-12-26)


### Bug Fixes

* start a hand-filtered cursor where a full build does when a build creates the table ([#2779](https://github.com/sqlstack-io/sqlbuild/issues/2779)) ([140c5a6](https://github.com/sqlstack-io/sqlbuild/commit/140c5a64a6fd86a5ff1ce88cb0184cfccec4603f))

## [0.410.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.409.8...v0.410.0) (2026-12-25)


### ⚠ BREAKING CHANGES

* check repeated and NULL keys on first builds and full refreshes ([#2782](https://github.com/sqlstack-io/sqlbuild/issues/2782))

### Bug Fixes

* check repeated and NULL keys on first builds and full refreshes ([#2782](https://github.com/sqlstack-io/sqlbuild/issues/2782)) ([af32a75](https://github.com/sqlstack-io/sqlbuild/commit/af32a75eda88e1054a460cf0bb74d02993c6abb1))

## [0.409.8](https://github.com/sqlstack-io/sqlbuild/compare/v0.409.7...v0.409.8) (2026-12-25)


### Bug Fixes

* check an immediate full rebuild in staging before it replaces the live table ([#2777](https://github.com/sqlstack-io/sqlbuild/issues/2777)) ([24873a9](https://github.com/sqlstack-io/sqlbuild/commit/24873a9587623478d85bd2c094e88403eb32b037))
* keep a Python node's helpers in its identity when the project sits in a folder named env ([#2778](https://github.com/sqlstack-io/sqlbuild/issues/2778)) ([a3e46d3](https://github.com/sqlstack-io/sqlbuild/commit/a3e46d34463ade50e6539c9cd95097cb485d5c04))
* **postgres:** stop views over a rebuilt table reading its old rows ([#2776](https://github.com/sqlstack-io/sqlbuild/issues/2776)) ([ca03ad4](https://github.com/sqlstack-io/sqlbuild/commit/ca03ad416ce7798140e3d47899526dba48374b57))

## [0.409.7](https://github.com/sqlstack-io/sqlbuild/compare/v0.409.6...v0.409.7) (2026-12-25)


### Bug Fixes

* fail on SQL Server text casts, seeds and code pages that would change text, and drop dead Fensu scopes ([c79f12f](https://github.com/sqlstack-io/sqlbuild/commit/c79f12f44fc6df2837467d1545f6ba9ef1e8867f))
* resolve an aliased join group's members when checking a build against open sources ([#2762](https://github.com/sqlstack-io/sqlbuild/issues/2762)) ([afdfbb0](https://github.com/sqlstack-io/sqlbuild/commit/afdfbb018240264f875dc2ed574dd64c4f2d5514))

## [0.409.6](https://github.com/sqlstack-io/sqlbuild/compare/v0.409.5...v0.409.6) (2026-12-25)


### Bug Fixes

* stop Snowflake --changed builds from rerunning models that read through __ref and __source ([#2773](https://github.com/sqlstack-io/sqlbuild/issues/2773)) ([a47822f](https://github.com/sqlstack-io/sqlbuild/commit/a47822f11df14f4f3f84b15abc3e40ff4136822e))

## [0.409.5](https://github.com/sqlstack-io/sqlbuild/compare/v0.409.4...v0.409.5) (2026-12-25)


### Bug Fixes

* export the types public sqlbuild signatures and contexts name, and check every one in Fensu ([#2764](https://github.com/sqlstack-io/sqlbuild/issues/2764)) ([037c209](https://github.com/sqlstack-io/sqlbuild/commit/037c209d1d84e31207a8c94f3e268a4decb5d4ba))
* support ClickHouse 26.12 alongside 26.1 ([#2768](https://github.com/sqlstack-io/sqlbuild/issues/2768)) ([d58cfac](https://github.com/sqlstack-io/sqlbuild/commit/d58cfac397cf83e23385b899e8a91693c416a8af))

## [0.409.4](https://github.com/sqlstack-io/sqlbuild/compare/v0.409.3...v0.409.4) (2026-12-25)


### Bug Fixes

* clear an emptied ClickHouse partition without replacing it from an empty source ([bacf1af](https://github.com/sqlstack-io/sqlbuild/commit/bacf1af08e8740ad917348a401bf4eb35a6ef090))
* fail on SQL Server text a declared type or an ignored type change would cut or change ([bacf1af](https://github.com/sqlstack-io/sqlbuild/commit/bacf1af08e8740ad917348a401bf4eb35a6ef090))

## [0.409.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.409.2...v0.409.3) (2026-12-24)


### Bug Fixes

* give more scalar types a type family, gated by the dialects that accept them ([d108dbf](https://github.com/sqlstack-io/sqlbuild/commit/d108dbff9dd73d43be28b2e92f6aa6f9110546b3))
* plans show SQL Server's real text lengths, and appending narrower text into a wider column is no longer refused ([d108dbf](https://github.com/sqlstack-io/sqlbuild/commit/d108dbff9dd73d43be28b2e92f6aa6f9110546b3))
* SQL Server snapshots refuse a longer text column, as Snowflake snapshots do ([d108dbf](https://github.com/sqlstack-io/sqlbuild/commit/d108dbff9dd73d43be28b2e92f6aa6f9110546b3))

## [0.409.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.409.1...v0.409.2) (2026-12-24)


### Performance Improvements

* list Recall delivery runs in rolling windows ([#2759](https://github.com/sqlstack-io/sqlbuild/issues/2759)) ([fa9262f](https://github.com/sqlstack-io/sqlbuild/commit/fa9262f40ee3945aab0ca5fb100d1b37b957489b))

## [0.409.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.409.0...v0.409.1) (2026-12-24)


### Performance Improvements

* list Recall deliveries from a few index entries per invocation ([#2755](https://github.com/sqlstack-io/sqlbuild/issues/2755)) ([6e43425](https://github.com/sqlstack-io/sqlbuild/commit/6e43425d4de79244b6f46c3f9f25d2e3e3b33446))

## [0.409.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.408.1...v0.409.0) (2026-12-23)


### Features

* pin SQLLoad 0.122.0 and bound loads and sinks by the run's cursor window ([#2749](https://github.com/sqlstack-io/sqlbuild/issues/2749)) ([2d6e72f](https://github.com/sqlstack-io/sqlbuild/commit/2d6e72f699a75076f902946a589558dd27eed453))


### Bug Fixes

* rebuild a renamed model once after upgrading, since migration fingerprints now come from the SQLBabel syntax tree ([00dbbc2](https://github.com/sqlstack-io/sqlbuild/commit/00dbbc2d044ce7fe876b3beb00322830f1622f7d))

## [0.408.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.408.0...v0.408.1) (2026-12-23)


### Bug Fixes

* build on SQLBabel 0.139.0, SQLMetric 0.21.1 and SQLClean 0.28.0 ([43ddea1](https://github.com/sqlstack-io/sqlbuild/commit/43ddea1c5f032896ab8167b9dd1574be2bf75392))
* give an ORDER BY or HAVING name that two select items output its own B003 help ([43ddea1](https://github.com/sqlstack-io/sqlbuild/commit/43ddea1c5f032896ab8167b9dd1574be2bf75392))
* stop a false B230 on ORDER BY of an aggregate output that an ungrouped input column also names ([43ddea1](https://github.com/sqlstack-io/sqlbuild/commit/43ddea1c5f032896ab8167b9dd1574be2bf75392))

## [0.408.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.407.0...v0.408.0) (2026-12-23)


### ⚠ BREAKING CHANGES

* refuse repeated unique_key rows in keyed writes, with opt-in newest_by ([#2737](https://github.com/sqlstack-io/sqlbuild/issues/2737))

### Features

* refuse repeated unique_key rows in keyed writes, with opt-in newest_by ([#2737](https://github.com/sqlstack-io/sqlbuild/issues/2737)) ([e6b36e2](https://github.com/sqlstack-io/sqlbuild/commit/e6b36e28e2becc7127e9284f4dd796ce00a01f1d))


### Bug Fixes

* filter DuckDB catalog reads by name with a semi-join ([#2743](https://github.com/sqlstack-io/sqlbuild/issues/2743)) ([295c204](https://github.com/sqlstack-io/sqlbuild/commit/295c2043eb43453014613b1da3816e112afdfa77))
* keep a Snowflake merge's stored column names as stored ([#2746](https://github.com/sqlstack-io/sqlbuild/issues/2746)) ([484e93c](https://github.com/sqlstack-io/sqlbuild/commit/484e93cd5a4f08d70c68dc8546ae102282a01880))
* quote the delta columns an incremental write selects ([#2745](https://github.com/sqlstack-io/sqlbuild/issues/2745)) ([5920cc4](https://github.com/sqlstack-io/sqlbuild/commit/5920cc4045d1976673a2ece095e86e6bc1bfb9cb))
* read a files load's table_name source in the load's schema, and refuse a Snowflake lookup with no database ([#2738](https://github.com/sqlstack-io/sqlbuild/issues/2738)) ([b7d2fc5](https://github.com/sqlstack-io/sqlbuild/commit/b7d2fc56e3fdf99050e364bef697b0e4a2b72898))

## [0.407.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.406.0...v0.407.0) (2026-12-23)


### Features

* add [settings] auto_widen and --allow-type-change-rebuild for loads, loaders and sinks ([#2730](https://github.com/sqlstack-io/sqlbuild/issues/2730)) ([af80d16](https://github.com/sqlstack-io/sqlbuild/commit/af80d16a92dbb426dec7fc1b3070adf122f3a23c))
* build on SQLBabel 0.132.1 ([#2716](https://github.com/sqlstack-io/sqlbuild/issues/2716)) ([ea0c323](https://github.com/sqlstack-io/sqlbuild/commit/ea0c32315b60070d67a8dd7f61060fc4888d076d))


### Performance Improvements

* stream reuse cache sections instead of copying them ([#2729](https://github.com/sqlstack-io/sqlbuild/issues/2729)) ([9cc3faa](https://github.com/sqlstack-io/sqlbuild/commit/9cc3faa92956aa1ebdf1dc5175ba3013e2f1bc44))

## [0.406.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.405.1...v0.406.0) (2026-12-22)


### Features

* load Snowflake files in place beside an internal stage, and show each load's route ([#2710](https://github.com/sqlstack-io/sqlbuild/issues/2710)) ([f37534f](https://github.com/sqlstack-io/sqlbuild/commit/f37534f2627a85fdd7cd2bfb1b1d6a5b797c03ba))


### Bug Fixes

* list direct column uses as written and inside CTEs ([#2725](https://github.com/sqlstack-io/sqlbuild/issues/2725)) ([9acb4c4](https://github.com/sqlstack-io/sqlbuild/commit/9acb4c4f8807169823cf404dc14a62e76d321c43))


### Performance Improvements

* defer protected SQL ranges and scan for lexical delimiters ([#2720](https://github.com/sqlstack-io/sqlbuild/issues/2720)) ([c81d856](https://github.com/sqlstack-io/sqlbuild/commit/c81d856a3761862a060078725366a3020bdf34bc))
* use up to eight workers for native compile phases ([#2723](https://github.com/sqlstack-io/sqlbuild/issues/2723)) ([033299f](https://github.com/sqlstack-io/sqlbuild/commit/033299f06ebe55cc4af865f5f465bdd30aadf13b))

## [0.405.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.405.0...v0.405.1) (2026-12-22)


### Performance Improvements

* group SQL test filename checks by source path ([#2717](https://github.com/sqlstack-io/sqlbuild/issues/2717)) ([6a17b50](https://github.com/sqlstack-io/sqlbuild/commit/6a17b50276a88eee5f7ded35c93c88890574e6c1))
* overlap compile reuse checks and copy replay reports once ([#2718](https://github.com/sqlstack-io/sqlbuild/issues/2718)) ([e65ff5c](https://github.com/sqlstack-io/sqlbuild/commit/e65ff5c553b4eb9b3a69f5cb8943ee38a7e57303))

## [0.405.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.404.0...v0.405.0) (2026-12-22)


### Features

* let a load run after Python that reads SQL when warehouse round trips are allowed ([#2704](https://github.com/sqlstack-io/sqlbuild/issues/2704)) ([3c60db2](https://github.com/sqlstack-io/sqlbuild/commit/3c60db2887076928831e3029222b33fe7ce9b8ec))


### Bug Fixes

* report a load whose plan a cancel stopped as cancelled, and pin SQLLoad 0.117.0 ([#2699](https://github.com/sqlstack-io/sqlbuild/issues/2699)) ([79b78f1](https://github.com/sqlstack-io/sqlbuild/commit/79b78f137858427fbee2b8c107ff92b818b3dd9f))

## [0.404.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.403.2...v0.404.0) (2026-12-22)


### Features

* trace rich column lineage with the native parsers ([#2696](https://github.com/sqlstack-io/sqlbuild/issues/2696)) ([fe0f611](https://github.com/sqlstack-io/sqlbuild/commit/fe0f611c4dd66c0bdc5a7ca0403d164cdb1f00bf))


### Bug Fixes

* reject cyclic Python audit metadata instead of crashing ([#2707](https://github.com/sqlstack-io/sqlbuild/issues/2707)) ([7ac6880](https://github.com/sqlstack-io/sqlbuild/commit/7ac6880b4ee55b550b05f6059aaa5a6ed5d06762))

## [0.403.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.403.1...v0.403.2) (2026-12-22)


### Bug Fixes

* quote seed column names so keyword and spaced headers load ([#2702](https://github.com/sqlstack-io/sqlbuild/issues/2702)) ([e4918fd](https://github.com/sqlstack-io/sqlbuild/commit/e4918fd987a63a46c7d85e0056cce56da754d8d9))
* refuse unknown top-level keys in sqlbuild_project.toml ([#2697](https://github.com/sqlstack-io/sqlbuild/issues/2697)) ([2f2adc8](https://github.com/sqlstack-io/sqlbuild/commit/2f2adc8762aad3ee1892358dd85c9dc010c27e2a))
* render float vars as plain decimals instead of exponent form ([#2701](https://github.com/sqlstack-io/sqlbuild/issues/2701)) ([1784371](https://github.com/sqlstack-io/sqlbuild/commit/178437126fea4bf008eb2da5207b67a02dffb5fc))

## [0.403.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.403.0...v0.403.1) (2026-12-22)


### Bug Fixes

* let Ctrl+C cancel running loads and sinks, and pin SQLLoad 0.115.0 ([#2687](https://github.com/sqlstack-io/sqlbuild/issues/2687)) ([6480627](https://github.com/sqlstack-io/sqlbuild/commit/648062795dd49d478b27f1a51429bacc43f19199))

## [0.403.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.402.0...v0.403.0) (2026-12-21)


### Features

* let watermark models load only ended periods ([#2684](https://github.com/sqlstack-io/sqlbuild/issues/2684)) ([2559c59](https://github.com/sqlstack-io/sqlbuild/commit/2559c598216cb302c3b35b81158a25106ce02bfc))


### Bug Fixes

* refuse a sink entry without write_strategy at compile ([#2683](https://github.com/sqlstack-io/sqlbuild/issues/2683)) ([7ae873d](https://github.com/sqlstack-io/sqlbuild/commit/7ae873d32e3dc5c945c4ae0fca9f0f08cc483ca5))
* report the PostgreSQL and SQLite statement rules compile used to drop ([#2686](https://github.com/sqlstack-io/sqlbuild/issues/2686)) ([5d5f3b2](https://github.com/sqlstack-io/sqlbuild/commit/5d5f3b2f9f4a181bd0168624440ee8e24fbaae2e))

## [0.402.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.401.1...v0.402.0) (2026-12-21)


### Features

* return every output column from ctx.columns without contract enforced; function, source, audit and test macros reading a partly declared model now need contract enforced ([#2678](https://github.com/sqlstack-io/sqlbuild/issues/2678)) ([e1bdcd0](https://github.com/sqlstack-io/sqlbuild/commit/e1bdcd0e893c97a9de1e59c4135a11da84f0a3cc))
* stop sink and load deliveries on cancel, and refuse sinks resolving to one table ([#2675](https://github.com/sqlstack-io/sqlbuild/issues/2675)) ([f4a0cf1](https://github.com/sqlstack-io/sqlbuild/commit/f4a0cf151208e38cdccecb132a9dcbd65147ff41))

## [0.401.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.401.0...v0.401.1) (2026-12-21)


### Bug Fixes

* fail SQL tests whose rows repeat a different number of times than expected ([#2666](https://github.com/sqlstack-io/sqlbuild/issues/2666)) ([c0ae457](https://github.com/sqlstack-io/sqlbuild/commit/c0ae4578c84b628c80a7344dbed86fe0d78994a9))
* refuse DuckDB schemas named like a database the connection sees ([#2672](https://github.com/sqlstack-io/sqlbuild/issues/2672)) ([9d1ac23](https://github.com/sqlstack-io/sqlbuild/commit/9d1ac23836ebe877d392886507e478f23139d18a))

## [0.401.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.400.0...v0.401.0) (2026-12-21)


### Features

* let rolling-window models load only periods that have ended; a cursor_start at or after the window end builds an empty table ([#2669](https://github.com/sqlstack-io/sqlbuild/issues/2669)) ([b22f92a](https://github.com/sqlstack-io/sqlbuild/commit/b22f92aa77f4b679454a59302fb42922e1d88e29))


### Bug Fixes

* pin DagNet 0.2.1 for audit metadata validation ([#2664](https://github.com/sqlstack-io/sqlbuild/issues/2664)) ([83033dd](https://github.com/sqlstack-io/sqlbuild/commit/83033dddc8ca8b604e38e4400e56ffb7525a4634))

## [0.400.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.399.0...v0.400.0) (2026-12-21)


### Features

* pin SQLLoad 0.113.1 and report session read counts ([#2661](https://github.com/sqlstack-io/sqlbuild/issues/2661)) ([092a353](https://github.com/sqlstack-io/sqlbuild/commit/092a353e8b967c71a7287c6e59a4fbadcdcfeb06))

## [0.399.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.398.2...v0.399.0) (2026-12-21)


### Features

* build semantic view exports as models SQLMetric generates ([#2658](https://github.com/sqlstack-io/sqlbuild/issues/2658)) ([eaff3c0](https://github.com/sqlstack-io/sqlbuild/commit/eaff3c0200c5481020d0d0a4adb9f50b095f83fd))


### Bug Fixes

* build a zero-lookback rolling window from cursor_start ([#2657](https://github.com/sqlstack-io/sqlbuild/issues/2657)) ([c2e9041](https://github.com/sqlstack-io/sqlbuild/commit/c2e9041e4d4ca6bb25195c3ee9b1ba4e58b93f96))

## [0.398.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.398.1...v0.398.2) (2026-12-21)


### Bug Fixes

* draw the run timeline's now line only inside its time window ([#2659](https://github.com/sqlstack-io/sqlbuild/issues/2659)) ([058e8ff](https://github.com/sqlstack-io/sqlbuild/commit/058e8ffe4e6e974f028fa46d0e45889e853b9c67))

## [0.398.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.398.0...v0.398.1) (2026-12-21)


### Bug Fixes

* use DagNet 0.1.2; after upgrading SQLBuild from 0.390.x–0.398.x with pip, run pip install --force-reinstall sqlbuild once ([41193d2](https://github.com/sqlstack-io/sqlbuild/commit/41193d29692b8ed04151da3c1713627cbacf8e51))

## [0.398.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.397.0...v0.398.0) (2026-12-21)


### Features

* publish a project's compiled semantic layer in its snapshot ([#2654](https://github.com/sqlstack-io/sqlbuild/issues/2654)) ([4946f1d](https://github.com/sqlstack-io/sqlbuild/commit/4946f1dc4f6e255a6a4e91d02da07999634e41e1))


### Bug Fixes

* run loads on SQLLoad 0.112.1 ([#2655](https://github.com/sqlstack-io/sqlbuild/issues/2655)) ([e9e708b](https://github.com/sqlstack-io/sqlbuild/commit/e9e708b889eed77b8dfaf2e3bbc895eb61802cf3))

## [0.397.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.396.0...v0.397.0) (2026-12-21)


### Features

* add sqb metrics schema, compile and query over SQLMetric ([#2650](https://github.com/sqlstack-io/sqlbuild/issues/2650)) ([69e3d73](https://github.com/sqlstack-io/sqlbuild/commit/69e3d738deabb1b8ed6fc5bfba0916b87d1febda))
* **sinks:** deliver model sinks into DuckDB files ([#2648](https://github.com/sqlstack-io/sqlbuild/issues/2648)) ([9dbe4e4](https://github.com/sqlstack-io/sqlbuild/commit/9dbe4e411d6f45d2aa8621152afc66a5b574df13))

## [0.396.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.395.0...v0.396.0) (2026-12-20)


### Features

* **sinks:** deliver model sinks through SQLLoad ([#2646](https://github.com/sqlstack-io/sqlbuild/issues/2646)) ([28adb32](https://github.com/sqlstack-io/sqlbuild/commit/28adb32255f93af7aa4a8b7f69613dda3030170d))


### Bug Fixes

* put a thread-scoped value back when the scoped call panics ([#2587](https://github.com/sqlstack-io/sqlbuild/issues/2587)) ([e8ca53e](https://github.com/sqlstack-io/sqlbuild/commit/e8ca53e4ba302bf7d29eb83182bdaf21bf29838a))

## [0.395.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.394.0...v0.395.0) (2026-12-20)


### ⚠ BREAKING CHANGES

* BigQuery, Databricks, DuckDB and MotherDuck connections used to ignore unknown keys, and Snowflake warned about them. A target connection with an unknown key now fails when the project is read.

### Features

* build on SQLBabel 0.121.0 ([#2641](https://github.com/sqlstack-io/sqlbuild/issues/2641)) ([2ba22d9](https://github.com/sqlstack-io/sqlbuild/commit/2ba22d90ed0fee4342378a7e051f3e43650e1bb4))


### Bug Fixes

* keep named sinks and their excludes in replayed runs and location plans ([#2645](https://github.com/sqlstack-io/sqlbuild/issues/2645)) ([527888e](https://github.com/sqlstack-io/sqlbuild/commit/527888e2f5d1c887e05950bbe22f77c11ef910ba))

## [0.394.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.393.0...v0.394.0) (2026-12-20)


### Features

* let ctx.columns read a model's inferred columns ([#2639](https://github.com/sqlstack-io/sqlbuild/issues/2639)) ([32477e2](https://github.com/sqlstack-io/sqlbuild/commit/32477e241bfa3c60c7df304925289141fa774156))


### Bug Fixes

* publish model sinks in location snapshots ([#2636](https://github.com/sqlstack-io/sqlbuild/issues/2636)) ([fe0482e](https://github.com/sqlstack-io/sqlbuild/commit/fe0482eec4b89403214972d56494e2dd7c9d6054))
* resume an exclusive append cursor at the target's full precision ([#2632](https://github.com/sqlstack-io/sqlbuild/issues/2632)) ([de65ab8](https://github.com/sqlstack-io/sqlbuild/commit/de65ab86082735e603d6543aed141b2b9dba3773))
* run loads on SQLLoad 0.111.1 ([#2634](https://github.com/sqlstack-io/sqlbuild/issues/2634)) ([6ca50ea](https://github.com/sqlstack-io/sqlbuild/commit/6ca50eaa7012e3c138bd6667d0cc0bfb5b95e542))

## [0.393.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.392.0...v0.393.0) (2026-12-20)


### Features

* build on SQLBabel 0.119.0 ([#2614](https://github.com/sqlstack-io/sqlbuild/issues/2614)) ([5af3071](https://github.com/sqlstack-io/sqlbuild/commit/5af3071b02c6ae53f631b6736757854c7ad632a8))
* warn when an enforced source's warehouse table has undeclared columns ([#2628](https://github.com/sqlstack-io/sqlbuild/issues/2628)) ([e1a1f46](https://github.com/sqlstack-io/sqlbuild/commit/e1a1f462de34344efdfae12ace0d2c2d535df74e))


### Bug Fixes

* check templated source connections again when their variables change ([#2631](https://github.com/sqlstack-io/sqlbuild/issues/2631)) ([f66d0e0](https://github.com/sqlstack-io/sqlbuild/commit/f66d0e075c9f3831f5424c037a302cc205bbbab5))
* keep a provider findable while parallel steps first use it ([#2630](https://github.com/sqlstack-io/sqlbuild/issues/2630)) ([5456b25](https://github.com/sqlstack-io/sqlbuild/commit/5456b25ba5e65b750cc6ec665a09d0174998bc83))

## [0.392.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.391.0...v0.392.0) (2026-12-20)


### ⚠ BREAKING CHANGES

* BigQuery, Databricks, DuckDB and MotherDuck connections used to ignore unknown keys, and Snowflake warned about them. A target connection with an unknown key now fails when the project is read.

### Features

* check semantic join reach and write target/semantic.json ([#2620](https://github.com/sqlstack-io/sqlbuild/issues/2620)) ([cf2f379](https://github.com/sqlstack-io/sqlbuild/commit/cf2f379e985d89ef0bcfff8eda119834b8a20b2d))
* let macros read declared columns with ctx.columns ([#2611](https://github.com/sqlstack-io/sqlbuild/issues/2611)) ([9bdfff3](https://github.com/sqlstack-io/sqlbuild/commit/9bdfff3b0edcf6f27da5c5c37ab1f2b539da7950))
* run loads on SQLLoad 0.111.0 ([#2609](https://github.com/sqlstack-io/sqlbuild/issues/2609)) ([f4a7ab7](https://github.com/sqlstack-io/sqlbuild/commit/f4a7ab79d763223a491d09b6b9b6ca1010a56540))
* run model sinks after their models and refuse a named sink whose model fails ([#2623](https://github.com/sqlstack-io/sqlbuild/issues/2623)) ([ea4b9d5](https://github.com/sqlstack-io/sqlbuild/commit/ea4b9d50822e0d6e474c404630066b7a4eb8a9f5))


### Bug Fixes

* keep same-named deferred relations from different schemas ([#2626](https://github.com/sqlstack-io/sqlbuild/issues/2626)) ([0ea601a](https://github.com/sqlstack-io/sqlbuild/commit/0ea601a87fe4616b51d5dc816f6117a8727bac69))
* retry a named job's failed nodes in a command-line build ([#2618](https://github.com/sqlstack-io/sqlbuild/issues/2618)) ([29a81d3](https://github.com/sqlstack-io/sqlbuild/commit/29a81d353cbc385aaf4353b9d9484fe66aa7e971))

## [0.391.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.390.0...v0.391.0) (2026-12-20)


### ⚠ BREAKING CHANGES

* BigQuery, Databricks, DuckDB and MotherDuck connections used to ignore unknown keys, and Snowflake warned about them. A target connection with an unknown key now fails when the project is read.

### Features

* plan model sinks and select them with sink: and kind:sink ([#2617](https://github.com/sqlstack-io/sqlbuild/issues/2617)) ([2967b5e](https://github.com/sqlstack-io/sqlbuild/commit/2967b5eaeb88c7b814944da431158319e092ff64))
* refuse semantic references the project doesn't declare at compile ([#2616](https://github.com/sqlstack-io/sqlbuild/issues/2616)) ([0486a63](https://github.com/sqlstack-io/sqlbuild/commit/0486a631b90ed209a0c752d95d9bfb9749ad7fa3))

## [0.390.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.389.0...v0.390.0) (2026-12-20)


### ⚠ BREAKING CHANGES

* **sinks:** BigQuery, Databricks, DuckDB and MotherDuck connections used to ignore unknown keys, and Snowflake warned about them. A target connection with an unknown key now fails when the project is read.

### Features

* read semantic files and the project's time spine at compile ([#2610](https://github.com/sqlstack-io/sqlbuild/issues/2610)) ([d65b86b](https://github.com/sqlstack-io/sqlbuild/commit/d65b86ba2ef6c6c98c0cb8571ceb69f4a2028c60))
* **sinks:** declare model sinks per target, checked at compile ([#2605](https://github.com/sqlstack-io/sqlbuild/issues/2605)) ([6f18856](https://github.com/sqlstack-io/sqlbuild/commit/6f18856ea678e80ac465fe84d5feb8f7ea3607ac))


### Bug Fixes

* bind columns inside typed date functions when planning binds source columns ([#2589](https://github.com/sqlstack-io/sqlbuild/issues/2589)) ([2517b3e](https://github.com/sqlstack-io/sqlbuild/commit/2517b3e8c17bb03f2206c07494dbefb6a684919e))
* pin polyglot to the release that groups keys only unknown-column sources hold ([#2594](https://github.com/sqlstack-io/sqlbuild/issues/2594)) ([bdb30f9](https://github.com/sqlstack-io/sqlbuild/commit/bdb30f9d9963e62db47f5d1f0f6c2c382c3a54ba))

## [0.389.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.388.1...v0.389.0) (2026-12-20)


### Features

* read MODEL semantic blocks and inherit entities from declared keys ([#2606](https://github.com/sqlstack-io/sqlbuild/issues/2606)) ([5a96f09](https://github.com/sqlstack-io/sqlbuild/commit/5a96f09cedbbfd3e80aaeabfec8953d547615c45))
* run loads on SQLLoad 0.109.0 ([#2603](https://github.com/sqlstack-io/sqlbuild/issues/2603)) ([5d7689b](https://github.com/sqlstack-io/sqlbuild/commit/5d7689b249540094988481f21ca930fc504859f0))


### Bug Fixes

* name a source's missing declared columns when the warehouse drops them ([#2601](https://github.com/sqlstack-io/sqlbuild/issues/2601)) ([7edbfbb](https://github.com/sqlstack-io/sqlbuild/commit/7edbfbb1e11b36ac03e35cea9bf834706cb735fb))

## [0.388.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.388.0...v0.388.1) (2026-12-19)


### Bug Fixes

* alternate the compile ratio guard's run order and refuse sqb preview without a model ([#2592](https://github.com/sqlstack-io/sqlbuild/issues/2592)) ([b6b233e](https://github.com/sqlstack-io/sqlbuild/commit/b6b233e08c0756a3c54fd83bc026461f241bde7d))
* check templated source connection settings where compile can read them ([#2600](https://github.com/sqlstack-io/sqlbuild/issues/2600)) ([b4a5f07](https://github.com/sqlstack-io/sqlbuild/commit/b4a5f07cf5f7b265027c2be7f9185e1888502c83))
* recover stalled control work and preserve group outcomes across interruptions ([#2581](https://github.com/sqlstack-io/sqlbuild/issues/2581)) ([1573cf5](https://github.com/sqlstack-io/sqlbuild/commit/1573cf5863147ffdd282fed6dc13d98af84be412))
* **ui:** keep a search hit in view when an earlier output page answers late ([#2593](https://github.com/sqlstack-io/sqlbuild/issues/2593)) ([ad3b1ee](https://github.com/sqlstack-io/sqlbuild/commit/ad3b1ee0a81724c16af4ebf7078b62269f427c04))

## [0.388.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.387.1...v0.388.0) (2026-12-19)


### Features

* read model tables through SQLBuild's session on SQLLoad 0.108.0 ([#2582](https://github.com/sqlstack-io/sqlbuild/issues/2582)) ([28f5b31](https://github.com/sqlstack-io/sqlbuild/commit/28f5b31d9d71847406d9cc3258f30f05387556a0))


### Bug Fixes

* accept a member retry while the group's other members report progress ([#2583](https://github.com/sqlstack-io/sqlbuild/issues/2583)) ([8ac2bec](https://github.com/sqlstack-io/sqlbuild/commit/8ac2becc8f6001bcb14797e3ef71bd29f578713a))


### Performance Improvements

* share plan keys across a group plan's members ([#2577](https://github.com/sqlstack-io/sqlbuild/issues/2577)) ([53be2d1](https://github.com/sqlstack-io/sqlbuild/commit/53be2d195d72bc496e8df8549bd2c72721295718))

## [0.387.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.387.0...v0.387.1) (2026-12-19)


### Bug Fixes

* bound each cargo tree call in the build features check ([#2574](https://github.com/sqlstack-io/sqlbuild/issues/2574)) ([2ed4b01](https://github.com/sqlstack-io/sqlbuild/commit/2ed4b01149d057e50273c20f60e4e933b0845dd6))


### Performance Improvements

* share snapshot sources. Stop old servers before upgrading. PostgreSQL refuses delegated source grants or a source owner without SELECT on snapshot nodes ([#2579](https://github.com/sqlstack-io/sqlbuild/issues/2579)) ([8509d0b](https://github.com/sqlstack-io/sqlbuild/commit/8509d0bbaff3656ba0deb68d82bf2fb0c95cd1f4))

## [0.387.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.386.0...v0.387.0) (2026-12-19)


### ⚠ BREAKING CHANGES

* BigQuery, Databricks, DuckDB and MotherDuck connections used to ignore unknown keys, and Snowflake warned about them. A target connection with an unknown key now fails when the project is read.

### Features

* preview a model's rows read-only from the CLI and a shared server ([#2533](https://github.com/sqlstack-io/sqlbuild/issues/2533)) ([f1c77a7](https://github.com/sqlstack-io/sqlbuild/commit/f1c77a7f3bcc0ff8af0ee9c67e90d52c418d84d9))


### Tests

* check every documented sign-in against the pinned SQLLoad ([#2561](https://github.com/sqlstack-io/sqlbuild/issues/2561)) ([9fdbca9](https://github.com/sqlstack-io/sqlbuild/commit/9fdbca90a5df1561c1fd7ee475ebc58d585aa510))

## [0.386.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.385.0...v0.386.0) (2026-12-19)


### ⚠ BREAKING CHANGES

* BigQuery, Databricks, DuckDB and MotherDuck connections used to ignore unknown keys, and Snowflake warned about them. A target connection with an unknown key now fails when the project is read.

### Features

* run loads on SQLLoad 0.107.0 and refuse connection keys SQLBuild can't read ([#2549](https://github.com/sqlstack-io/sqlbuild/issues/2549)) ([ae3a480](https://github.com/sqlstack-io/sqlbuild/commit/ae3a4803642a52fc1ec83ef667669caf7c2c5bc3))


### Bug Fixes

* **bigquery:** keep a replaced table's IAM bindings ([#2569](https://github.com/sqlstack-io/sqlbuild/issues/2569)) ([f7c4a77](https://github.com/sqlstack-io/sqlbuild/commit/f7c4a77bc4d1b79d67375485c1531a4eeae18389))
* bound control writer work across groups, workers, sensors and snapshot publication ([#2536](https://github.com/sqlstack-io/sqlbuild/issues/2536)) ([0b3d96c](https://github.com/sqlstack-io/sqlbuild/commit/0b3d96cf93e118986884509ce4899bef5125d9f1))
* **clickhouse:** name the setting a server locks instead of failing on connect ([#2550](https://github.com/sqlstack-io/sqlbuild/issues/2550)) ([837d289](https://github.com/sqlstack-io/sqlbuild/commit/837d289ccf116e11a578ac22bfe96ee74f75036f))
* let builds sharing a project clean compiled output at the same time ([#2571](https://github.com/sqlstack-io/sqlbuild/issues/2571)) ([d58300e](https://github.com/sqlstack-io/sqlbuild/commit/d58300e25257358d1a29cc32a6b4a479bf56c6e8))

## [0.385.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.384.0...v0.385.0) (2026-12-19)


### Features

* serve the detail the UI's pages read from the mock ([#2514](https://github.com/sqlstack-io/sqlbuild/issues/2514)) ([76fcaa9](https://github.com/sqlstack-io/sqlbuild/commit/76fcaa9a27375981fc2297ae462a5e589c4f53c2))


### Bug Fixes

* **clickhouse:** run loads with SQLLoad's settings and refuse clashing load connections ([#2548](https://github.com/sqlstack-io/sqlbuild/issues/2548)) ([8958098](https://github.com/sqlstack-io/sqlbuild/commit/895809887d2b770496568e54213a9c4f1e634dd0))
* **databricks:** keep a rebuilt table's grants and owner ([#2567](https://github.com/sqlstack-io/sqlbuild/issues/2567)) ([cf54c05](https://github.com/sqlstack-io/sqlbuild/commit/cf54c054c7c0d730810f8b3388b46c4620eb005b))
* give the scheduler's worker threads room for its launch path ([#2568](https://github.com/sqlstack-io/sqlbuild/issues/2568)) ([901b267](https://github.com/sqlstack-io/sqlbuild/commit/901b267e02e31d576485bcfaff220f8ddd4c7437))
* order planner waves through unselected nodes ([#2570](https://github.com/sqlstack-io/sqlbuild/issues/2570)) ([413b350](https://github.com/sqlstack-io/sqlbuild/commit/413b35005f1661999f4f97299357cfe7eccab523))
* retry missed warehouse interrupts and bound build shutdown after SIGTERM ([#2566](https://github.com/sqlstack-io/sqlbuild/issues/2566)) ([e60671a](https://github.com/sqlstack-io/sqlbuild/commit/e60671a5ee85658f80a4d5e90f79136461fa042f))
* **ui:** keep the Plan command on one line that scrolls sideways ([#2562](https://github.com/sqlstack-io/sqlbuild/issues/2562)) ([9f9ad82](https://github.com/sqlstack-io/sqlbuild/commit/9f9ad82180ae222db915ad4db1a8139501064fd1))
* wait through unselected models for gating audits, Python assets and write claims ([#2565](https://github.com/sqlstack-io/sqlbuild/issues/2565)) ([0118da3](https://github.com/sqlstack-io/sqlbuild/commit/0118da38b5cbde4bf5aabd80d343e4c062666022))

## [0.384.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.383.0...v0.384.0) (2026-12-18)


### ⚠ BREAKING CHANGES

* typed date constants and rules for unnamed strings and fixed dates ([#2542](https://github.com/sqlstack-io/sqlbuild/issues/2542))

### Features

* typed date constants and rules for unnamed strings and fixed dates ([#2542](https://github.com/sqlstack-io/sqlbuild/issues/2542)) ([7490c01](https://github.com/sqlstack-io/sqlbuild/commit/7490c01805f34be08940dc4e03ec24f02a3ec44f))


### Bug Fixes

* limit glibc arenas in SQLBuild servers ([#2557](https://github.com/sqlstack-io/sqlbuild/issues/2557)) ([71e7c26](https://github.com/sqlstack-io/sqlbuild/commit/71e7c2665b9d00253b742b8f233fd3c893a2feb4))
* refuse at compile the wait_for exclusions a group cannot publish ([#2551](https://github.com/sqlstack-io/sqlbuild/issues/2551)) ([fb117d1](https://github.com/sqlstack-io/sqlbuild/commit/fb117d1f0f5b34665e277825ff454c84ee7fc46b))
* share warehouse copy refreshes across plan slots ([#2554](https://github.com/sqlstack-io/sqlbuild/issues/2554)) ([0dfb2dc](https://github.com/sqlstack-io/sqlbuild/commit/0dfb2dcecf1aafc7bffa56e5c33a72737c8b1288))
* **snowflake:** give SQLLoad the s3 connection a load_method names for its stage ([#2556](https://github.com/sqlstack-io/sqlbuild/issues/2556)) ([cc2b067](https://github.com/sqlstack-io/sqlbuild/commit/cc2b067ef23d6c04c4bb746c23f4baebac7949e3))
* wait for selected models upstream through unselected models ([#2553](https://github.com/sqlstack-io/sqlbuild/issues/2553)) ([66bbcda](https://github.com/sqlstack-io/sqlbuild/commit/66bbcda2a4f19a02874ffc7db8d3cde603223ffb))

## [0.383.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.382.1...v0.383.0) (2026-12-18)


### Features

* name the roles that grant a refused permission ([#2529](https://github.com/sqlstack-io/sqlbuild/issues/2529)) ([d26b8af](https://github.com/sqlstack-io/sqlbuild/commit/d26b8affb2865993be654fd8de6481b7454629df))
* run loads on SQLLoad 0.105.0 ([#2540](https://github.com/sqlstack-io/sqlbuild/issues/2540)) ([8f07eb7](https://github.com/sqlstack-io/sqlbuild/commit/8f07eb70a82dbb6b82405bd87e285b0ca4ea3d20))


### Bug Fixes

* **clickhouse:** read a connection's dsn as SQLLoad does ([#2541](https://github.com/sqlstack-io/sqlbuild/issues/2541)) ([9c16a43](https://github.com/sqlstack-io/sqlbuild/commit/9c16a43b2bca480a6e1c50c2de4f2cf7b587aa7c))
* decode preview catalog records without a full intermediate JSON tree ([#2547](https://github.com/sqlstack-io/sqlbuild/issues/2547)) ([122d52d](https://github.com/sqlstack-io/sqlbuild/commit/122d52db6b74e59c33224c1f3920690f7c0abcc7))

## [0.382.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.382.0...v0.382.1) (2026-12-18)


### Bug Fixes

* **python:** run step cancel callbacks within a cancel grace ([#2293](https://github.com/sqlstack-io/sqlbuild/issues/2293)) ([6665625](https://github.com/sqlstack-io/sqlbuild/commit/66656251b4490f8a8a1cfe4d3513cf00f02a7708))

## [0.382.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.381.0...v0.382.0) (2026-12-18)


### Features

* start a load's readers as each of its tables loads ([#2521](https://github.com/sqlstack-io/sqlbuild/issues/2521)) ([31017fe](https://github.com/sqlstack-io/sqlbuild/commit/31017fe37012830508c0bd3ff247bf9990b9cb63))


### Bug Fixes

* bound the control writer while retrying a group member ([#2516](https://github.com/sqlstack-io/sqlbuild/issues/2516)) ([48616af](https://github.com/sqlstack-io/sqlbuild/commit/48616af5b22f569e23d2f8a1295fa562cdc6eb72))
* **clickhouse:** connect to the host, user and database a dsn names ([#2524](https://github.com/sqlstack-io/sqlbuild/issues/2524)) ([c497dc3](https://github.com/sqlstack-io/sqlbuild/commit/c497dc3e5eaac51148362dc3586f6238322c8d2c))
* **cli:** print why the server refused a request ([#2507](https://github.com/sqlstack-io/sqlbuild/issues/2507)) ([41f8943](https://github.com/sqlstack-io/sqlbuild/commit/41f89434fc7f49fc395a511ba7a682f2f35e997d))
* draw the run timeline's now line down every row ([#2530](https://github.com/sqlstack-io/sqlbuild/issues/2530)) ([a803b15](https://github.com/sqlstack-io/sqlbuild/commit/a803b15d5e0e13074ef225f14503b77b261dfb13))
* end sqb when it is stuck after Ctrl+C, and show its threads ([#2517](https://github.com/sqlstack-io/sqlbuild/issues/2517)) ([b9811e9](https://github.com/sqlstack-io/sqlbuild/commit/b9811e98ffda7e1d36169271bed6722b725a1a2f))
* enforce the type of plain project variable defaults ([#2496](https://github.com/sqlstack-io/sqlbuild/issues/2496)) ([78e2309](https://github.com/sqlstack-io/sqlbuild/commit/78e2309d14821ff5fc897be24b83dd33a0b75deb))
* keep scheduler leases and heartbeats live with at most one extra PostgreSQL connection per server ([#2506](https://github.com/sqlstack-io/sqlbuild/issues/2506)) ([d0b3ab8](https://github.com/sqlstack-io/sqlbuild/commit/d0b3ab8bc64c0887604dd1162cf94664b04d4734))
* keep starting workers alive during control writer contention ([#2515](https://github.com/sqlstack-io/sqlbuild/issues/2515)) ([dbed843](https://github.com/sqlstack-io/sqlbuild/commit/dbed843d1ef2925e75a51e56b5deb8f3c1b5b427))
* say why a compile runs in full and keep delta compiles in projects with jobs ([#2510](https://github.com/sqlstack-io/sqlbuild/issues/2510)) ([7a0307f](https://github.com/sqlstack-io/sqlbuild/commit/7a0307f601915f3e883e841ca2e926f2cb29a2be))
* **snowflake:** build into a schema the role owns without CREATE SCHEMA on the database ([#2511](https://github.com/sqlstack-io/sqlbuild/issues/2511)) ([d8ab8cd](https://github.com/sqlstack-io/sqlbuild/commit/d8ab8cd30bbf3cfa60424521ba408fe22a2aa36c))
* **sqlserver:** connect localhost to the loopback address ([#2523](https://github.com/sqlstack-io/sqlbuild/issues/2523)) ([939ef2b](https://github.com/sqlstack-io/sqlbuild/commit/939ef2bd73a18c14ffbe420afa294b7340c21aae))
* take a Postgres role and a Snowflake key passphrase string ([#2527](https://github.com/sqlstack-io/sqlbuild/issues/2527)) ([211be15](https://github.com/sqlstack-io/sqlbuild/commit/211be15a851b806aef68f7b694e631929b1865a2))
* **ui:** drop what the mock showed that the server doesn't report ([#2508](https://github.com/sqlstack-io/sqlbuild/issues/2508)) ([1c8ec99](https://github.com/sqlstack-io/sqlbuild/commit/1c8ec99a51cae502dc22b744ad3b7cf1944fd89e))
* **ui:** show a running node's rows so far on a phone's run timeline ([#2518](https://github.com/sqlstack-io/sqlbuild/issues/2518)) ([24bfecd](https://github.com/sqlstack-io/sqlbuild/commit/24bfecd2cd9b66313077c8e6b6a6f2bd07e59428))
* **ui:** show what the server sends that only the mock server showed ([#2500](https://github.com/sqlstack-io/sqlbuild/issues/2500)) ([29faf63](https://github.com/sqlstack-io/sqlbuild/commit/29faf634b33c35a0a6b64121dff0c1d48b5cd382))


### Performance Improvements

* pause the garbage collector while a location plans ([#2502](https://github.com/sqlstack-io/sqlbuild/issues/2502)) ([ba38722](https://github.com/sqlstack-io/sqlbuild/commit/ba38722da9a3cfc00dfc8d478609c67f36f99d56))
* wake a location's plan slots when a plan is queued ([#2497](https://github.com/sqlstack-io/sqlbuild/issues/2497)) ([4e184c1](https://github.com/sqlstack-io/sqlbuild/commit/4e184c1b28b0451d4e4e00bcfb6473ad8d9ae299))

## [0.381.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.380.0...v0.381.0) (2026-12-18)


### ⚠ BREAKING CHANGES

* a Postgres source connection under [connections.*] in a SQLLoad load names its database with dbname. One that writes database = "..." fails with "unknown field `database`, expected one of ... `dbname` ...". Rename the key to fix it. Warehouse targets, models and sources keep database.
* **sqlserver:** reject dbname and use database for the connection ([#2494](https://github.com/sqlstack-io/sqlbuild/issues/2494))

### Features

* build on SQLLoad 0.104.0 ([#2490](https://github.com/sqlstack-io/sqlbuild/issues/2490)) ([553431b](https://github.com/sqlstack-io/sqlbuild/commit/553431be8dfe01fe01f2033e5f281298c41be91e))
* support fixed-width text dates as timestamp cursors ([#2498](https://github.com/sqlstack-io/sqlbuild/issues/2498)) ([da56ad5](https://github.com/sqlstack-io/sqlbuild/commit/da56ad5d9941fb7928c18cf066a1878dec0e754e))


### Bug Fixes

* **sqlserver:** reject dbname and use database for the connection ([#2494](https://github.com/sqlstack-io/sqlbuild/issues/2494)) ([fc5fe96](https://github.com/sqlstack-io/sqlbuild/commit/fc5fe967cfa8d103af4f76f2eba57d1f9bc96be1))
* **ui:** draw the empty Plan page's starting points with its heading ([#2495](https://github.com/sqlstack-io/sqlbuild/issues/2495)) ([07cc30c](https://github.com/sqlstack-io/sqlbuild/commit/07cc30c66d29083d29d12d90f3fc8939a691b6fc))
* **ui:** follow a new version on Lineage, Plan and the sidebar count ([#2499](https://github.com/sqlstack-io/sqlbuild/issues/2499)) ([7a84f36](https://github.com/sqlstack-io/sqlbuild/commit/7a84f360168bf56d700db09bc5f00a204f3bb388))


### Performance Improvements

* build model identity metadata JSON with fewer Python objects ([#2492](https://github.com/sqlstack-io/sqlbuild/issues/2492)) ([3d51044](https://github.com/sqlstack-io/sqlbuild/commit/3d510446e02620c397a6542caf73e7c5eddf2a7f))

## [0.380.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.379.0...v0.380.0) (2026-12-17)


### ⚠ BREAKING CHANGES

* **sqlserver:** verify encrypted connections by default with mssql-python ([#2483](https://github.com/sqlstack-io/sqlbuild/issues/2483))

### Features

* keep a target's last full warehouse sync after its health reports age out ([#2485](https://github.com/sqlstack-io/sqlbuild/issues/2485)) ([4254c84](https://github.com/sqlstack-io/sqlbuild/commit/4254c8402e7ad52fb776d8d421467ef4d2500573))
* name the preparation step under way on a run's timeline ([#2481](https://github.com/sqlstack-io/sqlbuild/issues/2481)) ([655af76](https://github.com/sqlstack-io/sqlbuild/commit/655af76b9724699838671bbb0e86fd7c581ea4fe))
* report cursor caps within warn_after as notes ([#2476](https://github.com/sqlstack-io/sqlbuild/issues/2476)) ([345cd92](https://github.com/sqlstack-io/sqlbuild/commit/345cd928ee38e96468d160c4f853a35e1b7c29de))


### Bug Fixes

* keep a table's grants and owner when a model migration replaces it ([#2484](https://github.com/sqlstack-io/sqlbuild/issues/2484)) ([884bd82](https://github.com/sqlstack-io/sqlbuild/commit/884bd827cdfe900fda0793838d9ff2465c973111))
* **sqlserver:** verify encrypted connections by default with mssql-python ([#2483](https://github.com/sqlstack-io/sqlbuild/issues/2483)) ([6d81fe1](https://github.com/sqlstack-io/sqlbuild/commit/6d81fe1b221b475a4498618b35e94d43105123a5))


### Performance Improvements

* build a plan's scope edges once ([#2486](https://github.com/sqlstack-io/sqlbuild/issues/2486)) ([1d75f51](https://github.com/sqlstack-io/sqlbuild/commit/1d75f511b3f2e27ba93b9e5f94d37ff9ed731f70))
* share a project's scope graph across a group plan's members ([#2488](https://github.com/sqlstack-io/sqlbuild/issues/2488)) ([43883ea](https://github.com/sqlstack-io/sqlbuild/commit/43883ea93ec7842cd9fa50b797a5dd5ffe3efdcc))

## [0.379.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.378.0...v0.379.0) (2026-12-17)


### ⚠ BREAKING CHANGES

* **sqlserver:** build SQL Server tables as clustered columnstore, with a per-model index ([#2460](https://github.com/sqlstack-io/sqlbuild/issues/2460))

### Features

* build on SQLBabel 0.100.0 and sqlclean 0.23.0 ([#2478](https://github.com/sqlstack-io/sqlbuild/issues/2478)) ([0d12d61](https://github.com/sqlstack-io/sqlbuild/commit/0d12d6141a9f8104fc5403a5adbb8b5d11ef69d6))
* **sqlserver:** build SQL Server tables as clustered columnstore, with a per-model index ([#2460](https://github.com/sqlstack-io/sqlbuild/issues/2460)) ([90edb76](https://github.com/sqlstack-io/sqlbuild/commit/90edb7628e4fb2c0f94bf0e5d623d010e783b964))
* **ui:** list variables after --vars on the Plan page ([#2469](https://github.com/sqlstack-io/sqlbuild/issues/2469)) ([ccf812e](https://github.com/sqlstack-io/sqlbuild/commit/ccf812e1fba006b2f749580f506607f72991a137))
* **ui:** plain text in the selection bar selects the names containing it ([#2474](https://github.com/sqlstack-io/sqlbuild/issues/2474)) ([ecede27](https://github.com/sqlstack-io/sqlbuild/commit/ecede27954661bc4a86300a7e1e60bb2953b9701))


### Bug Fixes

* list info plan warnings as notes, not warnings ([#2479](https://github.com/sqlstack-io/sqlbuild/issues/2479)) ([f3ff955](https://github.com/sqlstack-io/sqlbuild/commit/f3ff955d64ae585fd20cc7505404f8a6c7e35ff8))
* plan job groups across the plan runtimes other slots give back ([#2480](https://github.com/sqlstack-io/sqlbuild/issues/2480)) ([62b3a4c](https://github.com/sqlstack-io/sqlbuild/commit/62b3a4c3f9ae4d40bc2debc85ab4f7f3ea30c29d))
* widen incremental decimal columns instead of failing on new values ([#2477](https://github.com/sqlstack-io/sqlbuild/issues/2477)) ([d9d4017](https://github.com/sqlstack-io/sqlbuild/commit/d9d4017110a85f5d72443074db7c6b6fbc0807fb))

## [0.378.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.377.0...v0.378.0) (2026-12-17)


### Features

* build on SQLBabel 0.99.0 and sqlclean 0.22.0 ([#2468](https://github.com/sqlstack-io/sqlbuild/issues/2468)) ([514066d](https://github.com/sqlstack-io/sqlbuild/commit/514066d6d152003c799fa7db647d54eb241e30e2))
* sign in to Databricks with OAuth client credentials ([#2473](https://github.com/sqlstack-io/sqlbuild/issues/2473)) ([33e57ac](https://github.com/sqlstack-io/sqlbuild/commit/33e57acb1608ce8e79082ab7c148216474d1758b))


### Bug Fixes

* keep the grants and owner of a table a rebuild replaces ([#2467](https://github.com/sqlstack-io/sqlbuild/issues/2467)) ([9a4c549](https://github.com/sqlstack-io/sqlbuild/commit/9a4c5492bd9417e84c551a23fb4e2b5d02ce3a38))
* refuse read_only on MotherDuck instead of opening a writable connection ([#2471](https://github.com/sqlstack-io/sqlbuild/issues/2471)) ([e08818b](https://github.com/sqlstack-io/sqlbuild/commit/e08818bd4e897820fe7c2fa7836008d527427494))
* use the requested BigQuery service account and reject conflicting credentials ([#2472](https://github.com/sqlstack-io/sqlbuild/issues/2472)) ([b5961bc](https://github.com/sqlstack-io/sqlbuild/commit/b5961bc3a958b57df1dd3b5a69be25bb20330060))

## [0.377.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.376.0...v0.377.0) (2026-12-17)


### ⚠ BREAKING CHANGES

* store declared column nullability on every warehouse ([#2458](https://github.com/sqlstack-io/sqlbuild/issues/2458))

### Bug Fixes

* store declared column nullability on every warehouse ([#2458](https://github.com/sqlstack-io/sqlbuild/issues/2458)) ([288f2a6](https://github.com/sqlstack-io/sqlbuild/commit/288f2a6d143f099e18e52897627a8c49b04e2dc0))
* **ui:** fit a suggestion's tags with a tappable +N, and say when the server can't check access ([#2464](https://github.com/sqlstack-io/sqlbuild/issues/2464)) ([9eeba68](https://github.com/sqlstack-io/sqlbuild/commit/9eeba68272e1e3490d82a3e58fc60d0cb7ad1aa2))

## [0.376.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.375.1...v0.376.0) (2026-12-17)


### ⚠ BREAKING CHANGES

* **sqlserver:** on SQL Server, new tables and seeds store bare VARCHAR, STRING and TEXT declarations as NVARCHAR(MAX).
* **load:** a connection on a warehouse other than Snowflake or MotherDuck that sets load_method, such as a DuckDB connection, now fails before anything runs. Remove load_method from that connection; SQLLoad picks each table's route itself, and sqb plan shows it.

### Features

* **load:** take session calls from the pinned SQLLoad and refuse a load_method it can't use ([#2456](https://github.com/sqlstack-io/sqlbuild/issues/2456)) ([79188cc](https://github.com/sqlstack-io/sqlbuild/commit/79188cc01fcdab800933dac526a1ceb1e624da42))


### Bug Fixes

* **sqlserver:** store bare VARCHAR, STRING and TEXT declarations as NVARCHAR(MAX) ([#2463](https://github.com/sqlstack-io/sqlbuild/issues/2463)) ([cb8efb8](https://github.com/sqlstack-io/sqlbuild/commit/cb8efb8ca0c73c0f786b1aafd755e0ea0bd45579))
* **ui:** end lost runs, plan cursor windows and nightly_all as the server does ([#2462](https://github.com/sqlstack-io/sqlbuild/issues/2462)) ([8702804](https://github.com/sqlstack-io/sqlbuild/commit/8702804dfceb93b36e63d9330bacb4e9d93bea6c))

## [0.375.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.375.0...v0.375.1) (2026-12-17)


### Bug Fixes

* **postgres:** find relations in mixed-case target schemas ([#2455](https://github.com/sqlstack-io/sqlbuild/issues/2455)) ([c6eec13](https://github.com/sqlstack-io/sqlbuild/commit/c6eec1361f895fa0aa5d6a3ee88b7df1aa793229))
* **ui:** refuse only the cursor ranges sqb refuses, and work the date list from the keyboard ([#2452](https://github.com/sqlstack-io/sqlbuild/issues/2452)) ([1457b14](https://github.com/sqlstack-io/sqlbuild/commit/1457b149226f3343c7a569120ef3be661b1e92ba))
* **ui:** word skipped members and refused launches as the server does ([#2457](https://github.com/sqlstack-io/sqlbuild/issues/2457)) ([8a98016](https://github.com/sqlstack-io/sqlbuild/commit/8a98016933ae66dbecf60feeec74f9cb66406671))

## [0.375.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.374.0...v0.375.0) (2026-12-17)


### ⚠ BREAKING CHANGES

* merge --vars by name over a named job's variables ([#2444](https://github.com/sqlstack-io/sqlbuild/issues/2444))

### Features

* merge --vars by name over a named job's variables ([#2444](https://github.com/sqlstack-io/sqlbuild/issues/2444)) ([7f74da1](https://github.com/sqlstack-io/sqlbuild/commit/7f74da1ee7debd2c2fee6235e05648a8ae079d3a))
* run loads on SQLLoad 0.100.0 ([#2448](https://github.com/sqlstack-io/sqlbuild/issues/2448)) ([7efcce0](https://github.com/sqlstack-io/sqlbuild/commit/7efcce0c8275ba578c548d1b885d5d6aeda02ce4))


### Bug Fixes

* SQL Server catalog reads work in a case-sensitive database ([#2445](https://github.com/sqlstack-io/sqlbuild/issues/2445)) ([b89413a](https://github.com/sqlstack-io/sqlbuild/commit/b89413a977a833e0bc5fc9ea70f0504a996983f1))
* **sqlserver:** build view and function models in a target that names a database ([#2453](https://github.com/sqlstack-io/sqlbuild/issues/2453)) ([200bdd9](https://github.com/sqlstack-io/sqlbuild/commit/200bdd9a2b5d839fea8167f3d66719bf1e42092a))
* **ui:** keep the Plan command's list open on Enter, say what it can't name, and show cursor ranges as one chip ([#2440](https://github.com/sqlstack-io/sqlbuild/issues/2440)) ([00e67e5](https://github.com/sqlstack-io/sqlbuild/commit/00e67e56c5102d9a9798bf237f6472f5234f836f))

## [0.374.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.373.1...v0.374.0) (2026-12-17)


### ⚠ BREAKING CHANGES

* an integer --end-cursor (or --end-cursor-int) now includes that value for loaders and Python assets, so ctx.cursor_end is one more than the flag. A loader window whose integer start equals its end loads that value instead of nothing.

### Features

* **ui:** suggest whole UTC days after the Plan command's cursor flags ([#2439](https://github.com/sqlstack-io/sqlbuild/issues/2439)) ([c8f2d25](https://github.com/sqlstack-io/sqlbuild/commit/c8f2d25b6195609da50f952825c924673f3a1170))


### Bug Fixes

* a first incremental build keeps rows whose cursor is NULL ([#2450](https://github.com/sqlstack-io/sqlbuild/issues/2450)) ([0edd017](https://github.com/sqlstack-io/sqlbuild/commit/0edd0170fb3d477e6de90f85cbd902742f831441))
* an integer end cursor includes that value for loaders ([#2443](https://github.com/sqlstack-io/sqlbuild/issues/2443)) ([53676a4](https://github.com/sqlstack-io/sqlbuild/commit/53676a467b19185ba93aea5f01928ec1aa72b6b2))
* sqb plan exits 1 when SQLLoad's plan of a load lists errors ([#2446](https://github.com/sqlstack-io/sqlbuild/issues/2446)) ([acfaf03](https://github.com/sqlstack-io/sqlbuild/commit/acfaf03bd962f48dd020d8fbc3a8d6737eacf88d))

## [0.373.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.373.0...v0.373.1) (2026-12-16)


### Bug Fixes

* run a cross-table audit as soon as its reads are built and hold back only what it gates ([#2441](https://github.com/sqlstack-io/sqlbuild/issues/2441)) ([ce5474a](https://github.com/sqlstack-io/sqlbuild/commit/ce5474a029731d9bb271f0dd1e6b1303eb4467cb))

## [0.373.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.372.0...v0.373.0) (2026-12-16)


### ⚠ BREAKING CHANGES

* a date end cursor includes that whole day for loaders and models ([#2433](https://github.com/sqlstack-io/sqlbuild/issues/2433))

### Features

* **ui:** open the Plan page with no command and starting points to pick from ([#2432](https://github.com/sqlstack-io/sqlbuild/issues/2432)) ([5faf54d](https://github.com/sqlstack-io/sqlbuild/commit/5faf54d72f7c81e625cb938f6b90fee7262c18d6))


### Bug Fixes

* a date end cursor includes that whole day for loaders and models ([#2433](https://github.com/sqlstack-io/sqlbuild/issues/2433)) ([207a8a6](https://github.com/sqlstack-io/sqlbuild/commit/207a8a6aaa828b18058bd81602ebc2d21fe863dc))
* audit a seed in staging before it replaces its table, as a table model is ([#2437](https://github.com/sqlstack-io/sqlbuild/issues/2437)) ([af4b430](https://github.com/sqlstack-io/sqlbuild/commit/af4b430f6bda66259133cb84213d31bb95bdb025))

## [0.372.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.371.1...v0.372.0) (2026-12-16)


### ⚠ BREAKING CHANGES

* failed:<run> now selects the nodes a stopped build never reached, and skipped:<run> no longer does. A node skipped because of a failure stays in skipped:<run>.

### Features

* build on SQLBabel 0.93.0 and sqlclean 0.21.0 ([#2435](https://github.com/sqlstack-io/sqlbuild/issues/2435)) ([e140c02](https://github.com/sqlstack-io/sqlbuild/commit/e140c028eeecb1707a0a430b7411ef775ac930dc))


### Bug Fixes

* **check:** select a past run's checks with run:, failed: and skipped: ([#2434](https://github.com/sqlstack-io/sqlbuild/issues/2434)) ([171c9dc](https://github.com/sqlstack-io/sqlbuild/commit/171c9dcccb78bce94466840c6984d1cf8b854032))
* record the nodes a stopped build never reached as not run ([#2431](https://github.com/sqlstack-io/sqlbuild/issues/2431)) ([a624d28](https://github.com/sqlstack-io/sqlbuild/commit/a624d28e43d24ba2d9319704c3410dc40a2352ec))

## [0.371.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.371.0...v0.371.1) (2026-12-16)


### Bug Fixes

* **ui:** a job run takes the plain --start-cursor and --end-cursor pair ([#2430](https://github.com/sqlstack-io/sqlbuild/issues/2430)) ([9b3a402](https://github.com/sqlstack-io/sqlbuild/commit/9b3a40222c5476cced87a669540770a2269b0e88))

## [0.371.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.370.0...v0.371.0) (2026-12-16)


### Features

* type project, target and local variables, with the default fixing the type ([#2424](https://github.com/sqlstack-io/sqlbuild/issues/2424)) ([6d7c339](https://github.com/sqlstack-io/sqlbuild/commit/6d7c339762a8cb4d999435188ede1aea219b511a))
* **ui:** show job group members held until a set time and upstreams they don't wait for ([#2427](https://github.com/sqlstack-io/sqlbuild/issues/2427)) ([75db974](https://github.com/sqlstack-io/sqlbuild/commit/75db974e797a6d85229604f93a798fd8032a50fe))


### Bug Fixes

* a member retry of failed nodes leaves a node that skipped itself, and says which version it runs ([#2423](https://github.com/sqlstack-io/sqlbuild/issues/2423)) ([c9d9acf](https://github.com/sqlstack-io/sqlbuild/commit/c9d9acfb2dc501bb73fa9f1915a5b2282f4d9818))
* **location:** count Python identity diffs in location plans so shared helpers fit ([#2425](https://github.com/sqlstack-io/sqlbuild/issues/2425)) ([0520d28](https://github.com/sqlstack-io/sqlbuild/commit/0520d28319dcf6a98f25573d9c5a51a28b7a6cf4))
* **recall:** keep recorded output in the order the terminal showed it ([#2428](https://github.com/sqlstack-io/sqlbuild/issues/2428)) ([1128d7c](https://github.com/sqlstack-io/sqlbuild/commit/1128d7ccabe8152cf599f0bb6eb6d7ae12221b16))

## [0.370.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.369.0...v0.370.0) (2026-12-16)


### Features

* every run command starts from the past run it selects from ([#2419](https://github.com/sqlstack-io/sqlbuild/issues/2419)) ([c0a8c37](https://github.com/sqlstack-io/sqlbuild/commit/c0a8c3738e5d39f7640288fee62aa3da64c83e3d))
* hold a group member until a time and let it skip waiting for chosen members ([#2415](https://github.com/sqlstack-io/sqlbuild/issues/2415)) ([babd637](https://github.com/sqlstack-io/sqlbuild/commit/babd63723f19073d7a1b21696037151f7d8d34ed))


### Bug Fixes

* **ui:** a refused command's log line gives its words and fix, not its error's code ([#2421](https://github.com/sqlstack-io/sqlbuild/issues/2421)) ([27a9e42](https://github.com/sqlstack-io/sqlbuild/commit/27a9e424c5c030f5499b117c768f450d21cf351d))

## [0.369.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.368.2...v0.369.0) (2026-12-16)


### Features

* build on SQLBabel 0.90.0 and sqlclean 0.20.0 ([#2418](https://github.com/sqlstack-io/sqlbuild/issues/2418)) ([1263527](https://github.com/sqlstack-io/sqlbuild/commit/1263527b915561e6bc95c835089b64f57de39453))
* read server runs and their logs with sqb runs and sqb logs, optionally without credentials ([#2416](https://github.com/sqlstack-io/sqlbuild/issues/2416)) ([d0e4876](https://github.com/sqlstack-io/sqlbuild/commit/d0e4876041047bbefa3da87655a6249ad34fee2c))


### Bug Fixes

* **ui:** a node that never ran under a refused command gives the command's words ([#2414](https://github.com/sqlstack-io/sqlbuild/issues/2414)) ([4707285](https://github.com/sqlstack-io/sqlbuild/commit/47072853b548e154fbb9f6d1d64885880cddd529))

## [0.368.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.368.1...v0.368.2) (2026-12-16)


### Bug Fixes

* refuse a job group backfill when no member takes its cursor window ([#2410](https://github.com/sqlstack-io/sqlbuild/issues/2410)) ([01b6870](https://github.com/sqlstack-io/sqlbuild/commit/01b687076e1c5dcfc4fa3471b84b37e9082111b3))

## [0.368.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.368.0...v0.368.1) (2026-12-16)


### Bug Fixes

* load loaders without a cursor in full in a windowed build ([#2408](https://github.com/sqlstack-io/sqlbuild/issues/2408)) ([f008fcd](https://github.com/sqlstack-io/sqlbuild/commit/f008fcd9a291b39ef02a1be193b056663f8c9328))

## [0.368.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.367.0...v0.368.0) (2026-12-16)


### Features

* read selections in the UI with sqb's own parser ([#2405](https://github.com/sqlstack-io/sqlbuild/issues/2405)) ([af5b058](https://github.com/sqlstack-io/sqlbuild/commit/af5b05847b48fd8622309a79fffd84eed7a4a9bf))


### Bug Fixes

* **ui:** show the values grouped plan warnings share ([#2407](https://github.com/sqlstack-io/sqlbuild/issues/2407)) ([23dbb8a](https://github.com/sqlstack-io/sqlbuild/commit/23dbb8a6701521b8b42ee3a29faef3f61b5a71aa))

## [0.367.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.366.0...v0.367.0) (2026-12-15)


### Features

* run local tests on SQLBabel 0.88.0 ([#2404](https://github.com/sqlstack-io/sqlbuild/issues/2404)) ([e2cd111](https://github.com/sqlstack-io/sqlbuild/commit/e2cd1119871d9a45a6160526d7c115a781a8f809))


### Bug Fixes

* a run that fails outside any node says why and what to do ([#2400](https://github.com/sqlstack-io/sqlbuild/issues/2400)) ([a89b751](https://github.com/sqlstack-io/sqlbuild/commit/a89b751e66de81270c0df25422b768a4726c214c))
* **recall:** deliver a worker invocation whose header never reached the server ([#2398](https://github.com/sqlstack-io/sqlbuild/issues/2398)) ([049126b](https://github.com/sqlstack-io/sqlbuild/commit/049126bf50e622c8cdbd5aa7ff57d45689cd973c))
* **ui:** draw a suggestion's + in Lineage's purple ([#2403](https://github.com/sqlstack-io/sqlbuild/issues/2403)) ([c0cd28e](https://github.com/sqlstack-io/sqlbuild/commit/c0cd28e3c9fad7a95fdd0e473c296fc11ffac9d1))
* **ui:** read run events and the first sync as the server sends them ([#2402](https://github.com/sqlstack-io/sqlbuild/issues/2402)) ([af35d52](https://github.com/sqlstack-io/sqlbuild/commit/af35d520e95e2f00aa9bd986621df10b7c5f9c25))

## [0.366.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.365.0...v0.366.0) (2026-12-15)


### Features

* **ui:** say which jobs a retry lets go on ([#2397](https://github.com/sqlstack-io/sqlbuild/issues/2397)) ([d9f0f8e](https://github.com/sqlstack-io/sqlbuild/commit/d9f0f8e4206c2168ce5f26c643ae9ba09492b2b8))


### Bug Fixes

* **ui:** lead a run's failure with its error and advice, never a node that didn't run ([#2395](https://github.com/sqlstack-io/sqlbuild/issues/2395)) ([3b195b3](https://github.com/sqlstack-io/sqlbuild/commit/3b195b3a0146ce6b12390ddd2c070468c9b534ee))
* **ui:** read ad-hoc refusals by their code ([#2399](https://github.com/sqlstack-io/sqlbuild/issues/2399)) ([f20ec98](https://github.com/sqlstack-io/sqlbuild/commit/f20ec980ff9ac9437d2d863299e26dfbd04e339d))

## [0.365.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.364.0...v0.365.0) (2026-12-15)


### Features

* build on SQLBabel 0.86.1 and sqlclean 0.18.0 ([#2378](https://github.com/sqlstack-io/sqlbuild/issues/2378)) ([5f8700c](https://github.com/sqlstack-io/sqlbuild/commit/5f8700c0270021d91646af6039525feee9564e61))
* **ui:** richer suggestions on the Plan page, taken only when chosen, and commands that wrap between whole flags ([#2385](https://github.com/sqlstack-io/sqlbuild/issues/2385)) ([6eac8dc](https://github.com/sqlstack-io/sqlbuild/commit/6eac8dc0b474781e44229f7109497d5ec3581320))


### Bug Fixes

* a nested extra path is reachable through its parent folder ([#2392](https://github.com/sqlstack-io/sqlbuild/issues/2392)) ([efd3bad](https://github.com/sqlstack-io/sqlbuild/commit/efd3badac577b08b50deed2a44a05f0ae04952a7))
* show variable values only to people with view.sql ([#2388](https://github.com/sqlstack-io/sqlbuild/issues/2388)) ([739ea13](https://github.com/sqlstack-io/sqlbuild/commit/739ea13ec180f52cd825d9f5105715085cad9c4f))
* **ui:** name a retried job's attempt on its row, linked to the one before ([#2393](https://github.com/sqlstack-io/sqlbuild/issues/2393)) ([4acba28](https://github.com/sqlstack-io/sqlbuild/commit/4acba285742e557d3c90b4d3303d07a9054bed95))

## [0.364.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.363.0...v0.364.0) (2026-12-15)


### Features

* an ad-hoc dry run locates the word it refuses ([#2390](https://github.com/sqlstack-io/sqlbuild/issues/2390)) ([8df2c85](https://github.com/sqlstack-io/sqlbuild/commit/8df2c853d47f058c1fcf5a8097faf11119e369e6))


### Bug Fixes

* **ui:** name a run's variables without their values, and leave withheld --vars out of its rerun ([#2389](https://github.com/sqlstack-io/sqlbuild/issues/2389)) ([31eef93](https://github.com/sqlstack-io/sqlbuild/commit/31eef93e9e36a31ddeb6ea8a23a82607eaabf089))

## [0.363.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.362.0...v0.363.0) (2026-12-15)


### Features

* **test:** run scenarios' Python functions locally and inspect test routing as JSON ([#2383](https://github.com/sqlstack-io/sqlbuild/issues/2383)) ([0c3d3bc](https://github.com/sqlstack-io/sqlbuild/commit/0c3d3bcb83198debe1e730e8a4c2cd5689d0f1ed))


### Bug Fixes

* **cursors:** compare an automatic start with its horizon at the cursor's grain ([#2386](https://github.com/sqlstack-io/sqlbuild/issues/2386)) ([e250675](https://github.com/sqlstack-io/sqlbuild/commit/e250675dc26bd00a3900e323ce05dc78a6404836))

## [0.362.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.361.5...v0.362.0) (2026-12-15)


### Features

* a command selecting from a past run starts from that run's settings ([#2359](https://github.com/sqlstack-io/sqlbuild/issues/2359)) ([1738a3b](https://github.com/sqlstack-io/sqlbuild/commit/1738a3b9c2a0751902848838dc6e8fbe00017137))

## [0.361.5](https://github.com/sqlstack-io/sqlbuild/compare/v0.361.4...v0.361.5) (2026-12-15)


### Bug Fixes

* **selectors:** leave a run's ignored audit failures out of failed: on the server ([#2369](https://github.com/sqlstack-io/sqlbuild/issues/2369)) ([44963eb](https://github.com/sqlstack-io/sqlbuild/commit/44963eb573be40e7f169cfd8ed2ea001c5b92eab))

## [0.361.4](https://github.com/sqlstack-io/sqlbuild/compare/v0.361.3...v0.361.4) (2026-12-15)


### Bug Fixes

* **ui:** plan a selection as typed, and offer --vars again ([#2375](https://github.com/sqlstack-io/sqlbuild/issues/2375)) ([128828d](https://github.com/sqlstack-io/sqlbuild/commit/128828dfd1f9ae2d2668c4bdf126d1b01be52b8b))

## [0.361.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.361.2...v0.361.3) (2026-12-14)


### Bug Fixes

* **ci:** read each build's crate tree once per side in the build feature check ([#2374](https://github.com/sqlstack-io/sqlbuild/issues/2374)) ([75115ed](https://github.com/sqlstack-io/sqlbuild/commit/75115ed27fb50f5a430f16586af335d1f1174a37))

## [0.361.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.361.1...v0.361.2) (2026-12-14)


### Bug Fixes

* **ui:** list a full refresh plan's models one by one ([#2370](https://github.com/sqlstack-io/sqlbuild/issues/2370)) ([b33f038](https://github.com/sqlstack-io/sqlbuild/commit/b33f0389b5532a2007e9f5d14ca203d65a024b7c))

## [0.361.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.361.0...v0.361.1) (2026-12-14)


### Bug Fixes

* **scenario:** take a microbatch model's first-build window from its scenario fixtures ([#2367](https://github.com/sqlstack-io/sqlbuild/issues/2367)) ([e6428ce](https://github.com/sqlstack-io/sqlbuild/commit/e6428ce6fb845253f675b814a069b796c30c2cce))
* **selectors:** rerun a recorded run without every audit sharing its audits' names ([#2368](https://github.com/sqlstack-io/sqlbuild/issues/2368)) ([8259d86](https://github.com/sqlstack-io/sqlbuild/commit/8259d8656e19ec49ce657b0869e163b22d87bbb2))

## [0.361.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.360.0...v0.361.0) (2026-12-14)


### Features

* **ui:** confirm a stop-first rerun of a running job in a short dialog ([#2364](https://github.com/sqlstack-io/sqlbuild/issues/2364)) ([b493713](https://github.com/sqlstack-io/sqlbuild/commit/b4937139090c152750b0202c19726cd1b6c93910))

## [0.360.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.359.0...v0.360.0) (2026-12-14)


### Features

* plan in up to four slots per location, each in its own runtime ([#2353](https://github.com/sqlstack-io/sqlbuild/issues/2353)) ([dcb6851](https://github.com/sqlstack-io/sqlbuild/commit/dcb6851828edee36086b3b6f8e596c4713f7839f))


### Bug Fixes

* **postgres:** run a merge's UPDATE and INSERT in one transaction ([#2363](https://github.com/sqlstack-io/sqlbuild/issues/2363)) ([e526419](https://github.com/sqlstack-io/sqlbuild/commit/e526419cafb0068bbe372be699574df736c4cbce))

## [0.359.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.358.0...v0.359.0) (2026-12-14)


### Features

* **ui:** the Rerun menu starts the rerun once confirmed ([#2340](https://github.com/sqlstack-io/sqlbuild/issues/2340)) ([4a5ec28](https://github.com/sqlstack-io/sqlbuild/commit/4a5ec28b998d86663f0a373400e8c77bdb77e59c))


### Bug Fixes

* a command whose Recall delivery outlives its shutdown budget exits with its own status ([#2355](https://github.com/sqlstack-io/sqlbuild/issues/2355)) ([4c20220](https://github.com/sqlstack-io/sqlbuild/commit/4c202205f92408cb4680bc9dd0e54581102373f9))
* keep a first Ctrl+C's late cancel from cutting scenario cleanup short ([#2348](https://github.com/sqlstack-io/sqlbuild/issues/2348)) ([c7de55e](https://github.com/sqlstack-io/sqlbuild/commit/c7de55eeeac40a42f8451ae393fbff6a4d06c3ce))
* **plan:** fingerprint every module a Python node reaches; Python nodes plan changed once after upgrading ([#2339](https://github.com/sqlstack-io/sqlbuild/issues/2339)) ([0bf34a3](https://github.com/sqlstack-io/sqlbuild/commit/0bf34a3fe0be29ebcfbb4bd028786b976eda55b1))
* **ui:** a group run's Cost tab keeps each job's cost of a node, and narrows by job and node ([#2357](https://github.com/sqlstack-io/sqlbuild/issues/2357)) ([78cd7d1](https://github.com/sqlstack-io/sqlbuild/commit/78cd7d1e6554567ab1173a8acfaffea0522163e6))
* **ui:** show a refused plan cancel in the error colour under the plan's progress ([#2362](https://github.com/sqlstack-io/sqlbuild/issues/2362)) ([262fe80](https://github.com/sqlstack-io/sqlbuild/commit/262fe80ea09c0230b55e0a71d88059eb5a77b0a9))
* **ui:** the Plan page hides the --defer-to hint ad hoc plans can't take, and the live-reads guard catches an unthrottled run read ([#2350](https://github.com/sqlstack-io/sqlbuild/issues/2350)) ([c853a4d](https://github.com/sqlstack-io/sqlbuild/commit/c853a4d6ecd5e6704f0464e3973384e9c6e555d1))

## [0.358.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.357.0...v0.358.0) (2026-12-14)


### ⚠ BREAKING CHANGES

* **test:** values the warehouse treats as equal but writes differently, such as 1 and 1.0 inside a VARIANT, now fail a SQL test.
* ctx.loader_connection, the SQLLoad source connection a loader names, is renamed ctx.source_connection, with no alias.

### Features

* refuse a load its identity can't write before it runs ([#2186](https://github.com/sqlstack-io/sqlbuild/issues/2186)) ([daab38a](https://github.com/sqlstack-io/sqlbuild/commit/daab38aaac9a925591de0f1d736a28906424de5b))


### Bug Fixes

* **plan:** read old-name view history in plan previews from the synced copy ([#2336](https://github.com/sqlstack-io/sqlbuild/issues/2336)) ([e330fea](https://github.com/sqlstack-io/sqlbuild/commit/e330fea4068c43feaf0101303095502c90c8f222))
* store snapshot bodies in bounded writer turns, encoded before each turn opens ([#2331](https://github.com/sqlstack-io/sqlbuild/issues/2331)) ([367079a](https://github.com/sqlstack-io/sqlbuild/commit/367079a1a2398d2f986f94df479644e225e21b52))
* **test:** compare VARIANT, OBJECT and ARRAY test columns by their JSON text ([#2343](https://github.com/sqlstack-io/sqlbuild/issues/2343)) ([b360351](https://github.com/sqlstack-io/sqlbuild/commit/b360351d0fd4c6cbf719593a89d54f1c1a11c077))
* **ui:** keep the Overview and run panels inside tablet and phone screens ([#2346](https://github.com/sqlstack-io/sqlbuild/issues/2346)) ([f3ac649](https://github.com/sqlstack-io/sqlbuild/commit/f3ac64925f1ba9a1e96e9916eee2a6ae1b39d028))
* **ui:** narrow a group run's graph and log by job and node, and say when picked jobs have no nodes ([#2345](https://github.com/sqlstack-io/sqlbuild/issues/2345)) ([cba0636](https://github.com/sqlstack-io/sqlbuild/commit/cba063654e46d2db26fcd913065056aa56aea7ca))
* **ui:** the demo recorder skips statement SQL, which the demo never reads ([#2344](https://github.com/sqlstack-io/sqlbuild/issues/2344)) ([d04dcae](https://github.com/sqlstack-io/sqlbuild/commit/d04dcae51887d5e12fb46c9c36b785a6cc1fe173))

## [0.357.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.356.0...v0.357.0) (2026-12-14)


### Features

* report a location as publishing while it sends a compiled snapshot, and log its size and time ([#2334](https://github.com/sqlstack-io/sqlbuild/issues/2334)) ([38dfe24](https://github.com/sqlstack-io/sqlbuild/commit/38dfe245533e338c1ee089940a07ba353371409f))
* **ui:** a Preparing line under each job of a group run ([#2337](https://github.com/sqlstack-io/sqlbuild/issues/2337)) ([8be2f84](https://github.com/sqlstack-io/sqlbuild/commit/8be2f84de4634d9f6d889a338f285605640da89c))


### Bug Fixes

* bound writer turns, cancel abandoned plans and count build Python toward concurrency ([#2276](https://github.com/sqlstack-io/sqlbuild/issues/2276)) ([208aafb](https://github.com/sqlstack-io/sqlbuild/commit/208aafb612f4bcd05f94f416a79567647e5dd109))
* **plan:** plan a recorded move as done when previewing from the synced copy ([#2333](https://github.com/sqlstack-io/sqlbuild/issues/2333)) ([78d028c](https://github.com/sqlstack-io/sqlbuild/commit/78d028ce640cc5b784ceaade91cb6f9aa2c9a2a0))
* **test:** split local refusals by who can act and avoid a DuckDB join defect ([#2329](https://github.com/sqlstack-io/sqlbuild/issues/2329)) ([7da75df](https://github.com/sqlstack-io/sqlbuild/commit/7da75df8e87b297be81acd2c9fc8255424103077))
* **ui:** draw a page only once its stylesheet has loaded ([#2335](https://github.com/sqlstack-io/sqlbuild/issues/2335)) ([1dd3bc6](https://github.com/sqlstack-io/sqlbuild/commit/1dd3bc61f8e8890fac7c717aca6c5b2447bba70c))

## [0.356.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.355.1...v0.356.0) (2026-12-13)


### Features

* run a janitor job's settings with sqb janitor --job ([#2325](https://github.com/sqlstack-io/sqlbuild/issues/2325)) ([ee3ef3d](https://github.com/sqlstack-io/sqlbuild/commit/ee3ef3d829c0376643bea99eef590f3ad5cbb111))
* **test:** extract [git] since_include paths with the --since base revision ([#2328](https://github.com/sqlstack-io/sqlbuild/issues/2328)) ([30207ce](https://github.com/sqlstack-io/sqlbuild/commit/30207ce9a337c7887a894464b7855d9c553ad620))
* **ui:** show a job as finishing once its nodes have all ended and its run hasn't ([#2316](https://github.com/sqlstack-io/sqlbuild/issues/2316)) ([9b4f0e5](https://github.com/sqlstack-io/sqlbuild/commit/9b4f0e5313796ada69c9eff345072f8bb1cbbbf0))


### Bug Fixes

* summarize control database writer waits and holds each contended minute and in health details ([#2324](https://github.com/sqlstack-io/sqlbuild/issues/2324)) ([fc6fb1a](https://github.com/sqlstack-io/sqlbuild/commit/fc6fb1a05d1dcb850fcb5520507214fc033d335f))
* **ui:** fit tablet widths and long names across pages ([#2326](https://github.com/sqlstack-io/sqlbuild/issues/2326)) ([5b6945d](https://github.com/sqlstack-io/sqlbuild/commit/5b6945da4c64ccbd35102c1829d0056062d566af))

## [0.355.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.355.0...v0.355.1) (2026-12-13)


### Bug Fixes

* **cli:** suggest a mistyped attached audit by its own name ([#2322](https://github.com/sqlstack-io/sqlbuild/issues/2322)) ([e4ecaec](https://github.com/sqlstack-io/sqlbuild/commit/e4ecaece02d9925b14c1b142809c26a8db5023a9))
* log writer waits per request, slow lease renewals and how late a lost lease was renewed ([#2323](https://github.com/sqlstack-io/sqlbuild/issues/2323)) ([58ab466](https://github.com/sqlstack-io/sqlbuild/commit/58ab4662b817976bd451970af35c4198692e9c98))
* **ui:** open the run page as soon as Run is pressed, with a Starting card until the server has the run ([#2315](https://github.com/sqlstack-io/sqlbuild/issues/2315)) ([23844aa](https://github.com/sqlstack-io/sqlbuild/commit/23844aa9b387d38395c3f0b8e4b43b90efbb987f))
* **ui:** read the checks and node states once on a cold page load, whichever answers first ([#2317](https://github.com/sqlstack-io/sqlbuild/issues/2317)) ([a770054](https://github.com/sqlstack-io/sqlbuild/commit/a7700542a235a8a94b3522f5a2ad20c05234080e))
* **ui:** the demo recorder opens only the pages a visitor can reach ([#2320](https://github.com/sqlstack-io/sqlbuild/issues/2320)) ([acb9c53](https://github.com/sqlstack-io/sqlbuild/commit/acb9c53f7ae8222b9d12dd3185abd75410502a66))

## [0.355.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.354.0...v0.355.0) (2026-12-13)


### Features

* **load:** pass SQLLoad's published session options and set source connections per target ([#2302](https://github.com/sqlstack-io/sqlbuild/issues/2302)) ([5c8356c](https://github.com/sqlstack-io/sqlbuild/commit/5c8356cbae85190c2e11d2abcf2275e48419d803))
* **ui:** a run's Graph badges each node with that run's checks ([#2308](https://github.com/sqlstack-io/sqlbuild/issues/2308)) ([91055cc](https://github.com/sqlstack-io/sqlbuild/commit/91055cc502357dc33486c0981e1754ec4fe3da61))
* **ui:** rerun a running job from the run page, stopping it first ([#2310](https://github.com/sqlstack-io/sqlbuild/issues/2310)) ([00e005c](https://github.com/sqlstack-io/sqlbuild/commit/00e005c657920f28b3fd4fc68ab1cf83e02ccd2a))


### Bug Fixes

* list each audit's node and column as fields, so a column holding ':' stays whole ([#2313](https://github.com/sqlstack-io/sqlbuild/issues/2313)) ([1544588](https://github.com/sqlstack-io/sqlbuild/commit/154458816bd57dff949a4f297504002b64d6b060))
* location reads, the watchdog's failing-location scan and state-history pruning keep writer turns bounded ([#2305](https://github.com/sqlstack-io/sqlbuild/issues/2305)) ([3429758](https://github.com/sqlstack-io/sqlbuild/commit/3429758fc6822a83e68cf2f37100e5cbd2a198d3))
* **location:** reconnect the history sync once when the warehouse login has expired ([#2300](https://github.com/sqlstack-io/sqlbuild/issues/2300)) ([4fb8316](https://github.com/sqlstack-io/sqlbuild/commit/4fb8316e7298c21bba797af9f5c17aeb8b1b5719))
* **ui:** a live log shows no row half under its header, and trigger switches keep clicks made during a save ([#2303](https://github.com/sqlstack-io/sqlbuild/issues/2303)) ([5914ff7](https://github.com/sqlstack-io/sqlbuild/commit/5914ff72a0a6226961fcf683fbf8e3681ac4a973))
* **ui:** every corner follows the theme, and check badges read in light theme ([#2312](https://github.com/sqlstack-io/sqlbuild/issues/2312)) ([14ec6cb](https://github.com/sqlstack-io/sqlbuild/commit/14ec6cba6ac7ac324e6152e327cb312996f1f551))
* **ui:** show a timeline row's elapsed time, with its node work in the tooltip ([#2314](https://github.com/sqlstack-io/sqlbuild/issues/2314)) ([c8e1f37](https://github.com/sqlstack-io/sqlbuild/commit/c8e1f37f000da737d436964089fe15a3bd9eb0a5))
* **ui:** show row counts, fit phone widths, group clone plans and note partly synced plans ([#2311](https://github.com/sqlstack-io/sqlbuild/issues/2311)) ([ef7599d](https://github.com/sqlstack-io/sqlbuild/commit/ef7599db5b3a1c070b55b480fa67fa9dbb847a60))

## [0.354.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.353.0...v0.354.0) (2026-12-13)


### ⚠ BREAKING CHANGES

* a job's run_event sensor no longer fires for a run of the job narrowed with select or exclude, and such a queued run no longer covers a schedule tick. RunEvent.scope now reports the scope of job runs too, so a rerun of a job reports RERUN_OF_FAILURES instead of FULL.

### Features

* run a server build naming jobs as those jobs' runs, and count narrowed job runs as partial ([#2299](https://github.com/sqlstack-io/sqlbuild/issues/2299)) ([0bb4014](https://github.com/sqlstack-io/sqlbuild/commit/0bb4014d22173868b5abb5a8ca2143dfc879b81d))


### Bug Fixes

* **ci:** compare pull requests with the main they are tested on ([#2297](https://github.com/sqlstack-io/sqlbuild/issues/2297)) ([be61d83](https://github.com/sqlstack-io/sqlbuild/commit/be61d83c646ace9cbdfc21bb4944984b790c238b))
* **recall:** read a target's Recall store without its env file ([#2298](https://github.com/sqlstack-io/sqlbuild/issues/2298)) ([48228b9](https://github.com/sqlstack-io/sqlbuild/commit/48228b99d8b0af02882fa98633278fd4f24149ec))
* **ui:** act on picked nodes from the run page, and record every page of the demo ([#2281](https://github.com/sqlstack-io/sqlbuild/issues/2281)) ([91fcd20](https://github.com/sqlstack-io/sqlbuild/commit/91fcd20b40364a7d7d76d6a3fc32a63eb92499c0))

## [0.353.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.352.0...v0.353.0) (2026-12-13)


### Features

* record slow server requests in Recall's server_requests view ([#2225](https://github.com/sqlstack-io/sqlbuild/issues/2225)) ([7e93244](https://github.com/sqlstack-io/sqlbuild/commit/7e93244c9dfeb509564a5debcc828ea58f841781))

## [0.352.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.351.0...v0.352.0) (2026-12-13)


### ⚠ BREAKING CHANGES

* ClickHouse tables no longer carry a `sqlbuild generation` table comment; the model description replaces it. Dropping and recreating a ClickHouse microbatch target outside SQLBuild no longer starts a new ledger generation.

### Features

* write warehouse comments on ClickHouse, MotherDuck and SQL Server ([#2238](https://github.com/sqlstack-io/sqlbuild/issues/2238)) ([53ac197](https://github.com/sqlstack-io/sqlbuild/commit/53ac197842b42511a82ca05ea209d07d78383a27))

## [0.351.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.350.0...v0.351.0) (2026-12-13)


### Features

* read the control database URL from SQLBUILD_CONTROL_DATABASE_URL_FILE and follow a rotated password without a restart ([b15116e](https://github.com/sqlstack-io/sqlbuild/commit/b15116e5c5e0b6559e2ca0fb1e4a7c7604abd5a7))
* sqb admin rotate-token --overlap-minutes keeps the old location token working for a window ([b15116e](https://github.com/sqlstack-io/sqlbuild/commit/b15116e5c5e0b6559e2ca0fb1e4a7c7604abd5a7))


### Bug Fixes

* a worker launched while its control server restarts waits for it instead of failing the run ([b15116e](https://github.com/sqlstack-io/sqlbuild/commit/b15116e5c5e0b6559e2ca0fb1e4a7c7604abd5a7))
* live updates recover from a silent or broken LISTEN session ([b15116e](https://github.com/sqlstack-io/sqlbuild/commit/b15116e5c5e0b6559e2ca0fb1e4a7c7604abd5a7))
* the control server stops waiting on a control database that no longer answers ([b15116e](https://github.com/sqlstack-io/sqlbuild/commit/b15116e5c5e0b6559e2ca0fb1e4a7c7604abd5a7))

## [0.350.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.349.0...v0.350.0) (2026-12-12)


### ⚠ BREAKING CHANGES

* builds replace dropped warehouse connections and set connection timeout defaults ([#2290](https://github.com/sqlstack-io/sqlbuild/issues/2290))

### Features

* --vars takes KEY=VALUE and repeats, and the Plan page reads quotes as a shell does ([#2286](https://github.com/sqlstack-io/sqlbuild/issues/2286)) ([488d3fc](https://github.com/sqlstack-io/sqlbuild/commit/488d3fc00dab91e806b0f30def3d58178d4548ba))
* let a server open republish to requests without credentials ([f5737bd](https://github.com/sqlstack-io/sqlbuild/commit/f5737bd2812096a38f4bdd419ed270713241d03a))


### Bug Fixes

* a republish requested while another of its target waits joins it ([f5737bd](https://github.com/sqlstack-io/sqlbuild/commit/f5737bd2812096a38f4bdd419ed270713241d03a))
* builds replace dropped warehouse connections and set connection timeout defaults ([#2290](https://github.com/sqlstack-io/sqlbuild/issues/2290)) ([d505a8b](https://github.com/sqlstack-io/sqlbuild/commit/d505a8ba8cebe79e7fa4c7a821a1fd381ac7d73b))
* rerun a job group's failed singular audit in the member that ran it ([#2291](https://github.com/sqlstack-io/sqlbuild/issues/2291)) ([32bec87](https://github.com/sqlstack-io/sqlbuild/commit/32bec879cf684b38e7d8e9d7c4216206aa3026d2))
* **server:** list the nodes each SQL test reads ([#2289](https://github.com/sqlstack-io/sqlbuild/issues/2289)) ([80a74ed](https://github.com/sqlstack-io/sqlbuild/commit/80a74ed87cd2f7802ac5320b66f9124dadb110ab))

## [0.349.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.348.0...v0.349.0) (2026-12-12)


### Features

* let a project stop requiring descriptions with [settings] require_descriptions ([#2249](https://github.com/sqlstack-io/sqlbuild/issues/2249)) ([0cbbf0d](https://github.com/sqlstack-io/sqlbuild/commit/0cbbf0d045e2fbb06a8774fa6e9ef56141d059a1))


### Bug Fixes

* let a server run plan and run the audits it selects ([#2246](https://github.com/sqlstack-io/sqlbuild/issues/2246)) ([9795fe5](https://github.com/sqlstack-io/sqlbuild/commit/9795fe57a7b072bd418898671d88dad4f4be674b))
* let builds that start together create shared schemas and state tables ([#2283](https://github.com/sqlstack-io/sqlbuild/issues/2283)) ([f99977a](https://github.com/sqlstack-io/sqlbuild/commit/f99977a3620524512b5b017f716779197c22e70f))
* **ui:** catalog panels and lists show names and values whole, and docs move everyday features out of Advanced ([#2248](https://github.com/sqlstack-io/sqlbuild/issues/2248)) ([404dfc3](https://github.com/sqlstack-io/sqlbuild/commit/404dfc37ccbddae873b1ec11521eedfef59c20c9))
* **ui:** run and node pages read only what changed, follow renamed nodes and suggest filters ([#2268](https://github.com/sqlstack-io/sqlbuild/issues/2268)) ([88816fb](https://github.com/sqlstack-io/sqlbuild/commit/88816fb5a07290b19b2e318171c1c5bd3f12939f))

## [0.348.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.347.0...v0.348.0) (2026-12-12)


### ⚠ BREAKING CHANGES

* **load:** Databricks loads (load: sources and @loader nodes) need volume on the Databricks connection; without it they fail with the fix.

### Features

* **load:** load through SQLLoad 0.97 sessions, staging Databricks loads in the connection's volume ([#2269](https://github.com/sqlstack-io/sqlbuild/issues/2269)) ([5ff4e71](https://github.com/sqlstack-io/sqlbuild/commit/5ff4e71b961d0a53dacee3b2da3825372ae3aaa3))
* retry a running group member, stopping it first ([#2259](https://github.com/sqlstack-io/sqlbuild/issues/2259)) ([a73cf81](https://github.com/sqlstack-io/sqlbuild/commit/a73cf81acf0c417cc1a72c0064bde5bdcbb93e90))


### Bug Fixes

* relaunch interrupted launches, wait out statement-limit timeouts, and report repeated scheduler fences ([#2278](https://github.com/sqlstack-io/sqlbuild/issues/2278)) ([544435f](https://github.com/sqlstack-io/sqlbuild/commit/544435f106a2b9b551a586d6c52ed147e454a40f))
* **ui:** the Rerun menu says it reruns downstream, and offers just what didn't succeed ([#2251](https://github.com/sqlstack-io/sqlbuild/issues/2251)) ([1a82f2d](https://github.com/sqlstack-io/sqlbuild/commit/1a82f2dba0df8a0be99d44e68821e674fa8d6cc6))
* write snapshot publications and warehouse history pages in set-based statements, and wait out a slow control server ([#2277](https://github.com/sqlstack-io/sqlbuild/issues/2277)) ([4ad05d6](https://github.com/sqlstack-io/sqlbuild/commit/4ad05d6be6f5d628daeb6af22d8f8478cef0333a))

## [0.347.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.346.0...v0.347.0) (2026-12-12)


### Features

* **ui:** retry a group run's job that built nothing from its row or its panel ([#2205](https://github.com/sqlstack-io/sqlbuild/issues/2205)) ([f1cdd6a](https://github.com/sqlstack-io/sqlbuild/commit/f1cdd6aa3f2ab674924cf083a370d0343a9283ff))


### Bug Fixes

* open a new local Recall store when another writer opens it at the same moment ([#2230](https://github.com/sqlstack-io/sqlbuild/issues/2230)) ([496647f](https://github.com/sqlstack-io/sqlbuild/commit/496647f83ba030a42cdc0c63e202ca377b6d1b7d))
* read each job group once per scheduler claim, however many members wait ([#2258](https://github.com/sqlstack-io/sqlbuild/issues/2258)) ([d3d0270](https://github.com/sqlstack-io/sqlbuild/commit/d3d027023e3772c0eb4ea2e7400c860f3adfe3ef))
* renew the scheduler lease outside the writer lock on PostgreSQL ([#2257](https://github.com/sqlstack-io/sqlbuild/issues/2257)) ([09ebce3](https://github.com/sqlstack-io/sqlbuild/commit/09ebce35d72c63ef10ee02b1629b0dc1786cf93f))
* say why location work is refused and flag lasting refusals ([#2245](https://github.com/sqlstack-io/sqlbuild/issues/2245)) ([ed2d4af](https://github.com/sqlstack-io/sqlbuild/commit/ed2d4af85e4a8c1b5f48c88eaac866437da8dfaf))
* sqb build refuses a clone job and names the sqb clone that runs it ([#2242](https://github.com/sqlstack-io/sqlbuild/issues/2242)) ([b29c25d](https://github.com/sqlstack-io/sqlbuild/commit/b29c25d61963cba26ca72d36a1cda01217af7d3d))
* **ui:** lists show their values in full at common desktop widths ([#2256](https://github.com/sqlstack-io/sqlbuild/issues/2256)) ([f8a6a01](https://github.com/sqlstack-io/sqlbuild/commit/f8a6a01f571c7beb85127f45f4fe92f774abf978))
* **ui:** stop a full refresh's plan section from reading pages forever ([#2260](https://github.com/sqlstack-io/sqlbuild/issues/2260)) ([88bb799](https://github.com/sqlstack-io/sqlbuild/commit/88bb79978f074f139bb6900dd9a0d594b9c6c075))
* write changed comments after in-place promotion, and name Snowflake quoted columns exactly ([#2235](https://github.com/sqlstack-io/sqlbuild/issues/2235)) ([80be47d](https://github.com/sqlstack-io/sqlbuild/commit/80be47dfa5db707ccaa1d4ba8ada433f4aa62542))

## [0.346.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.345.0...v0.346.0) (2026-12-12)


### ⚠ BREAKING CHANGES

* keep loaders' bookkeeping in loader_schema and own tables in default_schema ([#2222](https://github.com/sqlstack-io/sqlbuild/issues/2222))

### Features

* keep loaders' bookkeeping in loader_schema and own tables in default_schema ([#2222](https://github.com/sqlstack-io/sqlbuild/issues/2222)) ([40b10c1](https://github.com/sqlstack-io/sqlbuild/commit/40b10c10101d34e15823f458fdb70a7ad104af6c))


### Bug Fixes

* a failed audit reads as a failure on the run page ([#2228](https://github.com/sqlstack-io/sqlbuild/issues/2228)) ([59ae929](https://github.com/sqlstack-io/sqlbuild/commit/59ae929bac7e46b32575ed02ea06c60d3f2039c2))
* let concurrent first runs create PostgreSQL state tables without failing ([#2241](https://github.com/sqlstack-io/sqlbuild/issues/2241)) ([0c564df](https://github.com/sqlstack-io/sqlbuild/commit/0c564df79ef977c37a47b175bd515fe9d440c6bf))
* show a clone job's run on the Plan page as the sqb clone it executes ([#2240](https://github.com/sqlstack-io/sqlbuild/issues/2240)) ([c5aca21](https://github.com/sqlstack-io/sqlbuild/commit/c5aca21828c3901b2b8b008eef7aea73c2cdd81f))
* **ui:** a live page follows its change feed again when the stream falls silent ([#2202](https://github.com/sqlstack-io/sqlbuild/issues/2202)) ([0bb035a](https://github.com/sqlstack-io/sqlbuild/commit/0bb035aad1c72c530ee7711b5aa53c142365ff83))
* **ui:** limit run-page suggestions to the run, and keep a typed log search ([#2227](https://github.com/sqlstack-io/sqlbuild/issues/2227)) ([584133f](https://github.com/sqlstack-io/sqlbuild/commit/584133fd3d25b28ed41f2f2dc3fc249f3a1a9822))

## [0.345.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.344.0...v0.345.0) (2026-12-11)


### ⚠ BREAKING CHANGES

* write descriptions as comments on Snowflake, BigQuery and Databricks ([#2209](https://github.com/sqlstack-io/sqlbuild/issues/2209))

### Features

* run a job group filtered by node as one run of the group ([#2220](https://github.com/sqlstack-io/sqlbuild/issues/2220)) ([e883c60](https://github.com/sqlstack-io/sqlbuild/commit/e883c60f2db844bf890769e880c99f9aa9085fae))
* **ui:** fit, resize and middle-truncate the run log's Node and Job columns ([#2216](https://github.com/sqlstack-io/sqlbuild/issues/2216)) ([aaf4ce9](https://github.com/sqlstack-io/sqlbuild/commit/aaf4ce9ba34d9b187c723475954248dce6646b4f))
* write descriptions as comments on Snowflake, BigQuery and Databricks ([#2209](https://github.com/sqlstack-io/sqlbuild/issues/2209)) ([8b3a420](https://github.com/sqlstack-io/sqlbuild/commit/8b3a420eab5f248bbc473a8d27e61141ae7d46fc))


### Bug Fixes

* keep decoded snapshots up to a size limit instead of two, and log what the cache did ([#2218](https://github.com/sqlstack-io/sqlbuild/issues/2218)) ([b9c1833](https://github.com/sqlstack-io/sqlbuild/commit/b9c1833166b202d62788574c948c8d1970028ca2))
* keep watching the container of a launch that gives up without stopping it ([#2224](https://github.com/sqlstack-io/sqlbuild/issues/2224)) ([bb5ba5c](https://github.com/sqlstack-io/sqlbuild/commit/bb5ba5c39835f4cccf82c0340b7e32f82d088fcb))
* open a new SQLite control store when another process opens it at the same moment ([#2226](https://github.com/sqlstack-io/sqlbuild/issues/2226)) ([88b62f8](https://github.com/sqlstack-io/sqlbuild/commit/88b62f8e7e92ab1f94144056cf3f8bad229f9443))
* **orchestration:** start a large job group run without re-decoding its nodes ([#2219](https://github.com/sqlstack-io/sqlbuild/issues/2219)) ([437dd45](https://github.com/sqlstack-io/sqlbuild/commit/437dd4579e9c4b88dd4c1992a35a8862446aea58))
* **ui:** narrow a run's graph and log to what its tree shows ([#2223](https://github.com/sqlstack-io/sqlbuild/issues/2223)) ([f59eebf](https://github.com/sqlstack-io/sqlbuild/commit/f59eebf46beb5e6215215bb2283014aeafd0d0c8))

## [0.344.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.343.0...v0.344.0) (2026-12-11)


### Features

* **ui:** name the run timeline's preparation steps ([#2199](https://github.com/sqlstack-io/sqlbuild/issues/2199)) ([c463952](https://github.com/sqlstack-io/sqlbuild/commit/c4639525268e2db63d705f01b13896d1478477fa))


### Bug Fixes

* a failed microbatch full refresh no longer becomes the adopted history on DuckDB, PostgreSQL and MotherDuck ([#2203](https://github.com/sqlstack-io/sqlbuild/issues/2203)) ([b6a8804](https://github.com/sqlstack-io/sqlbuild/commit/b6a8804836329f7456d44738d26b0b80032393eb))
* planning again follows or replaces your unfinished plan instead of refusing ([#2167](https://github.com/sqlstack-io/sqlbuild/issues/2167)) ([1fd46a2](https://github.com/sqlstack-io/sqlbuild/commit/1fd46a2b5ffbee2350a0ab682d7fa469a6170fb5))
* reconnect an expired Snowflake login, and fail only the node whose result can't be recorded ([#2211](https://github.com/sqlstack-io/sqlbuild/issues/2211)) ([9825cef](https://github.com/sqlstack-io/sqlbuild/commit/9825cef50ba98cdf5a061592a7c29954cce0641c))
* retry a worker launch while the container API is unavailable ([#2179](https://github.com/sqlstack-io/sqlbuild/issues/2179)) ([596660c](https://github.com/sqlstack-io/sqlbuild/commit/596660c40e22a6ed4a42d609b9b8dda4b34a26d7))
* start a requested run's nodes pending in one statement ([#2213](https://github.com/sqlstack-io/sqlbuild/issues/2213)) ([86b9e5d](https://github.com/sqlstack-io/sqlbuild/commit/86b9e5d0f01f42ba06b222498aae039fb46b5eae))
* **ui:** describe the finished run's Rerun choices by their node states, without the single failed node row ([#2206](https://github.com/sqlstack-io/sqlbuild/issues/2206)) ([630b22e](https://github.com/sqlstack-io/sqlbuild/commit/630b22e4412216dad74d1107927a9b1ed0b3a652))
* **ui:** keep every run page toolbar control whole at narrow widths ([#2200](https://github.com/sqlstack-io/sqlbuild/issues/2200)) ([77ff87d](https://github.com/sqlstack-io/sqlbuild/commit/77ff87d5263fcffbbf6f7d5bd5eb83dd7b2540cc))
* **ui:** keep the run Graph room to pan in a short window, and the page scrolls to it ([#2210](https://github.com/sqlstack-io/sqlbuild/issues/2210)) ([d03e4bf](https://github.com/sqlstack-io/sqlbuild/commit/d03e4bfb228be209535a9a0197e7deed86e6e89f))
* **ui:** open the demo's run pages directly, and replay each run's log ([#2208](https://github.com/sqlstack-io/sqlbuild/issues/2208)) ([1954db0](https://github.com/sqlstack-io/sqlbuild/commit/1954db0434a12179143034ab38e6034fd7ac7d8a))
* **ui:** Run on the plan page opens the run even just after a pick ([#2215](https://github.com/sqlstack-io/sqlbuild/issues/2215)) ([f89c9c5](https://github.com/sqlstack-io/sqlbuild/commit/f89c9c5c6a67a937b3dccce7028fb3f1f33c3241))

## [0.343.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.342.0...v0.343.0) (2026-12-11)


### Features

* load files in place through a Snowflake external stage ([#2195](https://github.com/sqlstack-io/sqlbuild/issues/2195)) ([654713b](https://github.com/sqlstack-io/sqlbuild/commit/654713b66292542b7176f21b793947378958ee96))
* **ui:** list a trigger's recent runs and put its on/off switch in the page head ([#2198](https://github.com/sqlstack-io/sqlbuild/issues/2198)) ([de81a49](https://github.com/sqlstack-io/sqlbuild/commit/de81a49e7324e1453d5570def5080bf71bbf311a))


### Bug Fixes

* name the operation holding the control database's writer lock in errors, the log and health ([#2196](https://github.com/sqlstack-io/sqlbuild/issues/2196)) ([0915006](https://github.com/sqlstack-io/sqlbuild/commit/0915006bcc648e7bb81d2b14a1b7c435750c4444))
* reconcile warehouse history by record hash so a restarted location sends only what the server lacks ([#2194](https://github.com/sqlstack-io/sqlbuild/issues/2194)) ([1a04bf7](https://github.com/sqlstack-io/sqlbuild/commit/1a04bf7eb372f70497dbd22defce11904b43667f))
* **ui:** keep a job group member card's facts on one row that fits ([#2193](https://github.com/sqlstack-io/sqlbuild/issues/2193)) ([e38f2fd](https://github.com/sqlstack-io/sqlbuild/commit/e38f2fd05eafa313d301c24c0f3d4f7e3262ce04))

## [0.342.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.341.0...v0.342.0) (2026-12-11)


### ⚠ BREAKING CHANGES

* ctx.loader_connection, the SQLLoad source connection a loader names, is renamed ctx.source_connection, with no alias.

### Features

* let Python nodes declare the targets they run on ([#2164](https://github.com/sqlstack-io/sqlbuild/issues/2164)) ([3eebf7e](https://github.com/sqlstack-io/sqlbuild/commit/3eebf7e3a454ecb043894c704c63c12fc4edd36d))
* **ui:** Lineage draws folders that read each other as one box ([#2168](https://github.com/sqlstack-io/sqlbuild/issues/2168)) ([cff5059](https://github.com/sqlstack-io/sqlbuild/commit/cff505975fdcfde86b6488c111046e669816284f))
* write loads through a target's loader_connection ([#2159](https://github.com/sqlstack-io/sqlbuild/issues/2159)) ([4a9b906](https://github.com/sqlstack-io/sqlbuild/commit/4a9b9067585865446e8d30232ad29a57bd9c1307))


### Bug Fixes

* end large job groups in a fixed number of statements ([#2180](https://github.com/sqlstack-io/sqlbuild/issues/2180)) ([3dc6069](https://github.com/sqlstack-io/sqlbuild/commit/3dc6069e242e7f2aec68efafefc72b16b9b112e9))
* hash synced state's --changed identities as the planner does ([#2188](https://github.com/sqlstack-io/sqlbuild/issues/2188)) ([bd99096](https://github.com/sqlstack-io/sqlbuild/commit/bd99096c5bce61d35b5d80acbf0537ffae08432b))
* independent Python assets in a run execute side by side up to concurrency ([#2156](https://github.com/sqlstack-io/sqlbuild/issues/2156)) ([90f39a2](https://github.com/sqlstack-io/sqlbuild/commit/90f39a2e23658910cb83fccbbee8cc037bcab00e))
* keep Run off on the Plan page for a narrowed job group ([#2165](https://github.com/sqlstack-io/sqlbuild/issues/2165)) ([5206ee0](https://github.com/sqlstack-io/sqlbuild/commit/5206ee0ffec6a37e81a6402c35774991e1fbdd1f))
* plan again after a history sync page whose failed delivery may have applied ([#2178](https://github.com/sqlstack-io/sqlbuild/issues/2178)) ([f93ff05](https://github.com/sqlstack-io/sqlbuild/commit/f93ff0559f52449093b08be55359c1cc766ceae0))
* queue control database writers before they take a connection ([#2169](https://github.com/sqlstack-io/sqlbuild/issues/2169)) ([846954b](https://github.com/sqlstack-io/sqlbuild/commit/846954b21fc810a7175a2a5deb2f94d3b51170ce))
* size the control database pool for the server's workers ([#2170](https://github.com/sqlstack-io/sqlbuild/issues/2170)) ([c8d9c0b](https://github.com/sqlstack-io/sqlbuild/commit/c8d9c0bf5669f2740aec9a7b273de345ece2f0b0))
* start ready loaders beside unrelated Python assets under one concurrency budget ([#2176](https://github.com/sqlstack-io/sqlbuild/issues/2176)) ([671636a](https://github.com/sqlstack-io/sqlbuild/commit/671636a99b2880edf22896474dc457becd0b40f7))
* **ui:** a click on a switch that is still saving is sent after it, so the latest click wins ([#2189](https://github.com/sqlstack-io/sqlbuild/issues/2189)) ([cbff11f](https://github.com/sqlstack-io/sqlbuild/commit/cbff11f0942f5d8845c87811128608d40e76f573))
* **ui:** count what a wide sensor condition selects ([#2181](https://github.com/sqlstack-io/sqlbuild/issues/2181)) ([118cf24](https://github.com/sqlstack-io/sqlbuild/commit/118cf24e8ae3a9d7bd561ae77fa8c73f04d38f70))
* **ui:** draw a trigger's page from the list at once, so one slow read never leaves it blank ([#2185](https://github.com/sqlstack-io/sqlbuild/issues/2185)) ([2cf80c7](https://github.com/sqlstack-io/sqlbuild/commit/2cf80c7809750716644bbdc659e6ce58e30ad711))
* **ui:** keep a running row's tooltip steady on the run page ([#2190](https://github.com/sqlstack-io/sqlbuild/issues/2190)) ([7eb38b5](https://github.com/sqlstack-io/sqlbuild/commit/7eb38b5e6ce6664e1e40b36e955b6dc34be745d0))
* **ui:** Lineage starts on the first card inside a box larger than the view ([#2177](https://github.com/sqlstack-io/sqlbuild/issues/2177)) ([839f7f3](https://github.com/sqlstack-io/sqlbuild/commit/839f7f3d6f9a03d2ea14a9ba4249cde3373e6b57))
* **ui:** move trigger switches on the click, with a pending state and a toast on failure ([#2175](https://github.com/sqlstack-io/sqlbuild/issues/2175)) ([6ec9d36](https://github.com/sqlstack-io/sqlbuild/commit/6ec9d36633e486a7faf47950737ac48fae07542b))
* wait out a busy control database instead of reporting the history sync failing ([#2172](https://github.com/sqlstack-io/sqlbuild/issues/2172)) ([33ce15a](https://github.com/sqlstack-io/sqlbuild/commit/33ce15a407633bce65ba7a86af3b9f62a1fbb326))

## [0.341.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.340.0...v0.341.0) (2026-12-10)


### ⚠ BREAKING CHANGES

* DuckDB microbatch targets no longer carry a `sqlbuild-generation:` table comment; the model description replaces it on the first build after upgrading. Dropping and recreating a DuckDB target outside SQLBuild no longer starts a new ledger generation.

### Features

* list every lost run blocking nodes in Maintenance's Claims tab ([#2158](https://github.com/sqlstack-io/sqlbuild/issues/2158)) ([1f5c5cf](https://github.com/sqlstack-io/sqlbuild/commit/1f5c5cf1cef7274da287f45a6d4a678f7ebdec05))
* **ui:** show a single job's run timeline as the group run's folder tree ([#2162](https://github.com/sqlstack-io/sqlbuild/issues/2162)) ([0ad8df5](https://github.com/sqlstack-io/sqlbuild/commit/0ad8df54f7fc8c57eaaaa754c36a7163723890fa))
* write descriptions as warehouse comments on DuckDB and Postgres ([#2153](https://github.com/sqlstack-io/sqlbuild/issues/2153)) ([cce5a46](https://github.com/sqlstack-io/sqlbuild/commit/cce5a46bd477d65eee126f14cc30e31a55c18f57))


### Bug Fixes

* a rerun of a job run from its page stays a run of that job, with its settings and pools ([4cf49fc](https://github.com/sqlstack-io/sqlbuild/commit/4cf49fc81c212b755b90f176bfda8e753e74d351))
* draw a run's lineage through managed loaders, so a Python node leads to the source its loader fills ([#2161](https://github.com/sqlstack-io/sqlbuild/issues/2161)) ([66a04b6](https://github.com/sqlstack-io/sqlbuild/commit/66a04b6341bb829e253b373134389b482ff785ac))
* rerunning a job run from its page needs run.rerun, or run.adhoc with job.run on that job; run.adhoc alone is refused ([4cf49fc](https://github.com/sqlstack-io/sqlbuild/commit/4cf49fc81c212b755b90f176bfda8e753e74d351))


### Performance Improvements

* share project-wide planning work across one group plan's members ([#2155](https://github.com/sqlstack-io/sqlbuild/issues/2155)) ([5e6dc1c](https://github.com/sqlstack-io/sqlbuild/commit/5e6dc1cc2f672bada1b911d6195e75d2b929add2))

## [0.340.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.339.0...v0.340.0) (2026-12-10)


### Features

* clear a lost run's warehouse block after an age limit, or sooner when someone confirms its statements stopped ([4caf6b3](https://github.com/sqlstack-io/sqlbuild/commit/4caf6b362caaae3aac60f5477a8504834b216918))
* let a job group member start by a time of day in scheduled and sensor runs ([#2145](https://github.com/sqlstack-io/sqlbuild/issues/2145)) ([7d17cf5](https://github.com/sqlstack-io/sqlbuild/commit/7d17cf5d55f2289a076e4ef9f04ac581fd638a70))
* Recall names the group run and retry of a server job's invocation ([#2149](https://github.com/sqlstack-io/sqlbuild/issues/2149)) ([6bec1ea](https://github.com/sqlstack-io/sqlbuild/commit/6bec1ea122812e86300422640146fa44b2dcc644))


### Bug Fixes

* SQLLoad's Parquet loads into BigQuery now work, and stop at max_duration ([4caf6b3](https://github.com/sqlstack-io/sqlbuild/commit/4caf6b362caaae3aac60f5477a8504834b216918))

## [0.339.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.338.0...v0.339.0) (2026-12-10)


### Features

* cancel or force cancel one job of a group run ([#2144](https://github.com/sqlstack-io/sqlbuild/issues/2144)) ([75e6326](https://github.com/sqlstack-io/sqlbuild/commit/75e6326a5d64d9097bd4ba27f0cc5ab5f04ad5c3))
* **ui:** say what a waiting node or job waits for, from the scheduler ([#2148](https://github.com/sqlstack-io/sqlbuild/issues/2148)) ([24d86e1](https://github.com/sqlstack-io/sqlbuild/commit/24d86e18c3b4ec6ecacb01d181c9e5e06dec1ca5))


### Bug Fixes

* a member's retries count only its own retries in its group run ([#2147](https://github.com/sqlstack-io/sqlbuild/issues/2147)) ([9846956](https://github.com/sqlstack-io/sqlbuild/commit/9846956590247038e93f4de29ce5c0f959f07f4d))
* stop BigQuery copy and load jobs at max_duration, and give Databricks item limits queue grace ([#2150](https://github.com/sqlstack-io/sqlbuild/issues/2150)) ([c0bac78](https://github.com/sqlstack-io/sqlbuild/commit/c0bac7885a19645b6f26d0c42c421fe2b4f9aa38))

## [0.338.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.337.0...v0.338.0) (2026-12-10)


### Features

* add build_functions so one job creates functions and others only call them ([#2143](https://github.com/sqlstack-io/sqlbuild/issues/2143)) ([30acc66](https://github.com/sqlstack-io/sqlbuild/commit/30acc66f559a17d920c1805a85f02d2057a97ff2))
* copy the scheduler decisions about a run into the target Recall store ([#2142](https://github.com/sqlstack-io/sqlbuild/issues/2142)) ([8f473b3](https://github.com/sqlstack-io/sqlbuild/commit/8f473b39f44af0f4380891e34623b542e96f0d74))
* stop a lost run's warehouse statements before taking over its nodes ([#2136](https://github.com/sqlstack-io/sqlbuild/issues/2136)) ([d85ed76](https://github.com/sqlstack-io/sqlbuild/commit/d85ed760bba29c8d939be2480ad0bdb836f02ceb))
* write declared primary and foreign keys on BigQuery tables ([#2139](https://github.com/sqlstack-io/sqlbuild/issues/2139)) ([9909c79](https://github.com/sqlstack-io/sqlbuild/commit/9909c790d9e9549015023262817ab10d8e7c71e5))

## [0.337.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.336.1...v0.337.0) (2026-12-10)


### Features

* add your own query_tag text to a build's warehouse tags ([#2126](https://github.com/sqlstack-io/sqlbuild/issues/2126)) ([735e73c](https://github.com/sqlstack-io/sqlbuild/commit/735e73c1158c736cab35ef5c0686a590b298a7fe))
* skip events name the upstream they read and where the skip started ([#2138](https://github.com/sqlstack-io/sqlbuild/issues/2138)) ([3a6d9a2](https://github.com/sqlstack-io/sqlbuild/commit/3a6d9a2ebc5178de145309f2c46ca48325322fd7))

## [0.336.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.336.0...v0.336.1) (2026-12-10)


### Bug Fixes

* readers of a soft-skipped load run while its source table exists ([#2135](https://github.com/sqlstack-io/sqlbuild/issues/2135)) ([67c33a7](https://github.com/sqlstack-io/sqlbuild/commit/67c33a7b443fe7351d61738245f4485f53631348))

## [0.336.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.335.0...v0.336.0) (2026-12-10)


### ⚠ BREAKING CHANGES

* group members decide skips as one build does ([#2113](https://github.com/sqlstack-io/sqlbuild/issues/2113))

### Features

* cancel a run's warehouse statements and confirm they stopped ([#2130](https://github.com/sqlstack-io/sqlbuild/issues/2130)) ([6f8b72a](https://github.com/sqlstack-io/sqlbuild/commit/6f8b72a89c68b16d5ee67bfe1c8933b08b878c0c))
* **server:** log slow API requests with where their time went ([#2128](https://github.com/sqlstack-io/sqlbuild/issues/2128)) ([9a19670](https://github.com/sqlstack-io/sqlbuild/commit/9a19670ccdf02b78d1a599213856b08bee794f0d))


### Bug Fixes

* group members decide skips as one build does ([#2113](https://github.com/sqlstack-io/sqlbuild/issues/2113)) ([8f39028](https://github.com/sqlstack-io/sqlbuild/commit/8f39028b582b824e870d768d543a5f1f6140d7a3))
* **server:** serve the current snapshot from the decode cache and decode each publication for its first reader ([#2132](https://github.com/sqlstack-io/sqlbuild/issues/2132)) ([c4c271b](https://github.com/sqlstack-io/sqlbuild/commit/c4c271beddcf045ef3239d20ae1ad037db55b899))

## [0.335.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.334.0...v0.335.0) (2026-12-09)


### Features

* tag every warehouse statement with its command, target, job and run ([#2120](https://github.com/sqlstack-io/sqlbuild/issues/2120)) ([db30c11](https://github.com/sqlstack-io/sqlbuild/commit/db30c11022210684fdbdf80b89764b0b25e2a72f))
* **ui:** the demo's Cost page has sample history before its recorded day ([#2104](https://github.com/sqlstack-io/sqlbuild/issues/2104)) ([41b5495](https://github.com/sqlstack-io/sqlbuild/commit/41b5495706b5f19c69244487166d3a72dd6b0565))


### Bug Fixes

* functions resolve CTX templates in the target schema and database ([#2122](https://github.com/sqlstack-io/sqlbuild/issues/2122)) ([75edd8c](https://github.com/sqlstack-io/sqlbuild/commit/75edd8cb342bf1202e991b7c888b69d9621206a4))
* **ui:** an open tab loads the new build after a deploy instead of drawing unstyled ([#2115](https://github.com/sqlstack-io/sqlbuild/issues/2115)) ([395d3c9](https://github.com/sqlstack-io/sqlbuild/commit/395d3c97727791be871a117d0cc4dfa67cba1799))
* **ui:** light mode reads as one surface, with darker secondary text ([#2116](https://github.com/sqlstack-io/sqlbuild/issues/2116)) ([0900eda](https://github.com/sqlstack-io/sqlbuild/commit/0900eda2e80245b39efb5b84e048350ec1c29661))
* **ui:** Lineage on a phone opens at the readable zoom ([#2124](https://github.com/sqlstack-io/sqlbuild/issues/2124)) ([b0ba570](https://github.com/sqlstack-io/sqlbuild/commit/b0ba570f03d433d878896e7bdfa4f857a21a76ac))
* **ui:** timeline hour labels keep clear of the Now tag ([#2125](https://github.com/sqlstack-io/sqlbuild/issues/2125)) ([9ad3127](https://github.com/sqlstack-io/sqlbuild/commit/9ad3127f9c472896bc77d810fd812e1e3c8b6dbe))

## [0.334.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.333.0...v0.334.0) (2026-12-09)


### ⚠ BREAKING CHANGES

* declared primary and foreign keys backed by built-in audits ([#2111](https://github.com/sqlstack-io/sqlbuild/issues/2111))

### Features

* declared primary and foreign keys backed by built-in audits ([#2111](https://github.com/sqlstack-io/sqlbuild/issues/2111)) ([8a2657d](https://github.com/sqlstack-io/sqlbuild/commit/8a2657df46d041dc9637607abd3254689c52729e))


### Bug Fixes

* never read a CTX-templated target schema as a schema name ([#2119](https://github.com/sqlstack-io/sqlbuild/issues/2119)) ([8273173](https://github.com/sqlstack-io/sqlbuild/commit/8273173c4b49189582d85fe6cc61f56aa23c2432))
* seeds resolve CTX target templates and read quoted CSV headers ([#2101](https://github.com/sqlstack-io/sqlbuild/issues/2101)) ([99b81a4](https://github.com/sqlstack-io/sqlbuild/commit/99b81a4ea15d42448a982c90d58b6ab6a3827850))
* **ui:** Lineage fits a phone screen ([#2112](https://github.com/sqlstack-io/sqlbuild/issues/2112)) ([4890895](https://github.com/sqlstack-io/sqlbuild/commit/48908959cfde20c8f2f6dbd367b669c6026a3c4d))
* **ui:** the run timeline measures its scale without forcing a layout ([#2118](https://github.com/sqlstack-io/sqlbuild/issues/2118)) ([3788679](https://github.com/sqlstack-io/sqlbuild/commit/3788679aa48434fa1bcf10f596ea84e24ca81fbf))

## [0.333.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.332.0...v0.333.0) (2026-12-09)


### Features

* **ui:** the demo's logo leads back to sqlbuild.com ([#2105](https://github.com/sqlstack-io/sqlbuild/issues/2105)) ([e81c0c9](https://github.com/sqlstack-io/sqlbuild/commit/e81c0c9e623fce0d4fd7f2054d4eb5a20e8314ca))


### Bug Fixes

* a build creates only the functions its selected nodes call, and exclude applies last ([#2083](https://github.com/sqlstack-io/sqlbuild/issues/2083)) ([2abfb2d](https://github.com/sqlstack-io/sqlbuild/commit/2abfb2d89d1058d1c331b40f98b95301f527a2a4))
* **ui:** check, trigger and job pages fit a phone screen ([#2108](https://github.com/sqlstack-io/sqlbuild/issues/2108)) ([6d295f5](https://github.com/sqlstack-io/sqlbuild/commit/6d295f5a955f52bc16e9eb7cc271a43c9f9c1215))
* **ui:** Runs filter help and Cost's toolbar fit a phone screen ([#2110](https://github.com/sqlstack-io/sqlbuild/issues/2110)) ([7515700](https://github.com/sqlstack-io/sqlbuild/commit/7515700cffcd72502ad323235c9590fe37f55712))
* **ui:** Settings, Changes, Plan and catalog pages fit a phone screen ([#2109](https://github.com/sqlstack-io/sqlbuild/issues/2109)) ([5afe007](https://github.com/sqlstack-io/sqlbuild/commit/5afe007949a9a6f17d1495153dd0e8fbfd085ed6))
* **ui:** the run timeline fits a phone screen ([#2107](https://github.com/sqlstack-io/sqlbuild/issues/2107)) ([cae786e](https://github.com/sqlstack-io/sqlbuild/commit/cae786eb981a7c44b7392edf89b4a7a7231280c0))

## [0.332.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.331.0...v0.332.0) (2026-12-09)


### Features

* set run_tests per target and project ([9fe33f6](https://github.com/sqlstack-io/sqlbuild/commit/9fe33f68b6089e7d201c1e1a3230845a889ced40))
* **ui:** cost page shows dollar change, one share, daily bars and biggest movers ([#2100](https://github.com/sqlstack-io/sqlbuild/issues/2100)) ([5b7383f](https://github.com/sqlstack-io/sqlbuild/commit/5b7383f82fb8c296a61c11659772ef5a42aebff6))
* **ui:** show the running SQLBuild version and SQLStack in the sidebar ([#2099](https://github.com/sqlstack-io/sqlbuild/issues/2099)) ([3489413](https://github.com/sqlstack-io/sqlbuild/commit/348941335b94f2f14cb0072a03a437ebfaf5db7b))


### Bug Fixes

* adding a [settings] key or changing run_tests no longer makes sqb test --since select every test ([9fe33f6](https://github.com/sqlstack-io/sqlbuild/commit/9fe33f68b6089e7d201c1e1a3230845a889ced40))
* **ui:** the demo's cost days end on the visitor's day ([#2102](https://github.com/sqlstack-io/sqlbuild/issues/2102)) ([d48811a](https://github.com/sqlstack-io/sqlbuild/commit/d48811ad80558ee72481aa7cf9f25a2351f14314))

## [0.331.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.330.0...v0.331.0) (2026-12-09)


### ⚠ BREAKING CHANGES

* BigQuery runs replace_key models with one atomic MERGE ([#2093](https://github.com/sqlstack-io/sqlbuild/issues/2093))

### Bug Fixes

* BigQuery runs replace_key models with one atomic MERGE ([#2093](https://github.com/sqlstack-io/sqlbuild/issues/2093)) ([3fdd3b3](https://github.com/sqlstack-io/sqlbuild/commit/3fdd3b35461bee9b48a2fd76aeeb9e671a98eaa9))
* history sync pages fingerprints by key columns and reports slow reads as slow ([#2094](https://github.com/sqlstack-io/sqlbuild/issues/2094)) ([8c911c4](https://github.com/sqlstack-io/sqlbuild/commit/8c911c407ebb22df340eacf8792772fe7bae70be))

## [0.330.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.329.0...v0.330.0) (2026-12-09)


### Features

* report a janitor run's preparation steps and discover its project once ([#2090](https://github.com/sqlstack-io/sqlbuild/issues/2090)) ([f4180fd](https://github.com/sqlstack-io/sqlbuild/commit/f4180fd21289c0b22e8769547195ad1625025c7c))
* show which queued group jobs are ready for a worker and mark queued retries ([#2086](https://github.com/sqlstack-io/sqlbuild/issues/2086)) ([b864bd8](https://github.com/sqlstack-io/sqlbuild/commit/b864bd87372029a7723e0329b365b8728b2acadd))


### Bug Fixes

* build the Linux wheels with one codegen unit and fail any wheel over 95 MiB ([#2087](https://github.com/sqlstack-io/sqlbuild/issues/2087)) ([1643c67](https://github.com/sqlstack-io/sqlbuild/commit/1643c675c52b067864f88e727fe8c00fc578eb84))

## [0.329.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.328.0...v0.329.0) (2026-12-09)


### ⚠ BREAKING CHANGES

* upgrade the server, its schedulers, every location and every worker together, since older workers can't read new claims:

### Features

* select jobs with job: and job groups with job_group: ([#2085](https://github.com/sqlstack-io/sqlbuild/issues/2085)) ([19383d1](https://github.com/sqlstack-io/sqlbuild/commit/19383d19903b8892ed2ca3010e4e997c2e49e899))

## [0.328.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.327.0...v0.328.0) (2026-12-08)


### ⚠ BREAKING CHANGES

* env_file wins over inherited variables and is read for every unit of work ([#2077](https://github.com/sqlstack-io/sqlbuild/issues/2077))

### Features

* report each step of a clone run's preparation and split the Preparing bar into them ([#2081](https://github.com/sqlstack-io/sqlbuild/issues/2081)) ([607f60b](https://github.com/sqlstack-io/sqlbuild/commit/607f60be093218aae98c462178c401ee46dc35fb))


### Bug Fixes

* env_file wins over inherited variables and is read for every unit of work ([#2077](https://github.com/sqlstack-io/sqlbuild/issues/2077)) ([dbdc085](https://github.com/sqlstack-io/sqlbuild/commit/dbdc085c337f7b222e627a8bf5269ce4d615fceb))

## [0.327.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.326.0...v0.327.0) (2026-12-08)


### Features

* **ui:** name the run holding a node's write claim on its timeline row ([#2080](https://github.com/sqlstack-io/sqlbuild/issues/2080)) ([939bbd2](https://github.com/sqlstack-io/sqlbuild/commit/939bbd2c1dd434ee0f1cd81ac78d9e48ccb8aa90))


### Bug Fixes

* create a contracted table in declared order when compile can't name its columns ([#2079](https://github.com/sqlstack-io/sqlbuild/issues/2079)) ([9366776](https://github.com/sqlstack-io/sqlbuild/commit/9366776b07b0318b9e10bea259b244fda31c4382))

## [0.326.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.325.0...v0.326.0) (2026-12-08)


### Features

* report each plan step while a location plans, and let Run start before the plan finishes ([#2074](https://github.com/sqlstack-io/sqlbuild/issues/2074)) ([0d559dd](https://github.com/sqlstack-io/sqlbuild/commit/0d559dd74bcd776a81ce6e91fce5360f18b99686))


### Bug Fixes

* the warehouse catalog sync no longer fails on build work relations or unreadable views ([#2076](https://github.com/sqlstack-io/sqlbuild/issues/2076)) ([d0985cb](https://github.com/sqlstack-io/sqlbuild/commit/d0985cba6f89bfc9ed7fe791947a7dc05281b5d4))

## [0.325.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.324.1...v0.325.0) (2026-12-08)


### ⚠ BREAKING CHANGES

* a newly created table with an enforced contract follows the contract's column order rather than the query's. Custom materializations that INSERT without a column list should name their columns.

### Bug Fixes

* create contracted tables in their declared column order ([#2069](https://github.com/sqlstack-io/sqlbuild/issues/2069)) ([46bf469](https://github.com/sqlstack-io/sqlbuild/commit/46bf46946bfca85b91fed4c908f7511b08bac58a))

## [0.324.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.324.0...v0.324.1) (2026-12-08)


### Bug Fixes

* a worker's refused report keeps the server's reason, and always resends a failure without its reason code ([#2071](https://github.com/sqlstack-io/sqlbuild/issues/2071)) ([68f4085](https://github.com/sqlstack-io/sqlbuild/commit/68f40850b9669802c70bffe159d6eb60d8b3bd5c))

## [0.324.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.323.1...v0.324.0) (2026-12-08)


### ⚠ BREAKING CHANGES

* a DuckDB connection without database now fails; set a file path, or :memory: for a throwaway database.

### Bug Fixes

* a DuckDB connection must name its database, and :memory: is one database per connection ([#2066](https://github.com/sqlstack-io/sqlbuild/issues/2066)) ([9056178](https://github.com/sqlstack-io/sqlbuild/commit/90561780dba509fbeac8d3a449546d4850ef8872))

## [0.323.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.323.0...v0.323.1) (2026-12-08)


### Bug Fixes

* a failed run says why with a reason code, and a refused report names its field ([#2064](https://github.com/sqlstack-io/sqlbuild/issues/2064)) ([ec51743](https://github.com/sqlstack-io/sqlbuild/commit/ec51743132863fff0cce47e8d3713ca3468227e8))

## [0.323.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.322.0...v0.323.0) (2026-12-08)


### ⚠ BREAKING CHANGES

* GET /api/locations/{location_id}/targets/{target}/runs and GET /api/control/locations/{location_id}/targets/{target}/runs (listPersonRuns) now answer `{ "runs": [...], "unreadable": [...] }` instead of an array of runs.

### Bug Fixes

* a group member whose stored record can't be read fails as a member instead of stopping the scheduler ([#2062](https://github.com/sqlstack-io/sqlbuild/issues/2062)) ([65dac67](https://github.com/sqlstack-io/sqlbuild/commit/65dac67cbe15554ea35d2585a1bf21e6a24abf6a))

## [0.322.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.321.0...v0.322.0) (2026-12-08)


### ⚠ BREAKING CHANGES

* GET /api/locations/{location_id}/targets/{target}/runs and GET /api/control/locations/{location_id}/targets/{target}/runs (listPersonRuns) now answer `{ "runs": [...], "unreadable": [...] }` instead of an array of runs.

### Bug Fixes

* one queued run whose stored record can't be read fails alone instead of stopping admission ([#2061](https://github.com/sqlstack-io/sqlbuild/issues/2061)) ([c14865f](https://github.com/sqlstack-io/sqlbuild/commit/c14865fd829b5b24b5af69a5ecf66fb36c176673))

## [0.321.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.320.0...v0.321.0) (2026-12-08)


### ⚠ BREAKING CHANGES

* merge refuses staged rows whose unique key holds a NULL ([#2056](https://github.com/sqlstack-io/sqlbuild/issues/2056))

### Features

* a catch-up tick records the schedule times it covers ([#2060](https://github.com/sqlstack-io/sqlbuild/issues/2060)) ([193b654](https://github.com/sqlstack-io/sqlbuild/commit/193b65417a2fefb50ff9df57a299622e77d17ae8))
* set how long a location waits before retrying a failed history read ([#2053](https://github.com/sqlstack-io/sqlbuild/issues/2053)) ([8187e9f](https://github.com/sqlstack-io/sqlbuild/commit/8187e9f9abccfaa3cfc1813feddf02de232faf2a))


### Bug Fixes

* merge refuses staged rows whose unique key holds a NULL ([#2056](https://github.com/sqlstack-io/sqlbuild/issues/2056)) ([e86209e](https://github.com/sqlstack-io/sqlbuild/commit/e86209e3fd62579036c3d1cb5c012685db4b8c60))

## [0.320.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.319.1...v0.320.0) (2026-12-08)


### ⚠ BREAKING CHANGES

* GET /api/locations/{location_id}/targets/{target}/runs and GET /api/control/locations/{location_id}/targets/{target}/runs (listPersonRuns) now answer `{ "runs": [...], "unreadable": [...] }` instead of an array of runs.

### Bug Fixes

* run listings name a run row they can't read instead of failing ([#2048](https://github.com/sqlstack-io/sqlbuild/issues/2048)) ([e182152](https://github.com/sqlstack-io/sqlbuild/commit/e1821521aa9a900db72e511353887441481f9496))
* **ui:** a search centre during a refit slides straight to the node instead of to the fit and back ([#2054](https://github.com/sqlstack-io/sqlbuild/issues/2054)) ([7263a93](https://github.com/sqlstack-io/sqlbuild/commit/7263a93c813588092a6ef83a403bff8a6ffed29d))

## [0.319.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.319.0...v0.319.1) (2026-12-07)


### Bug Fixes

* a trigger read that fails after a publication warns once instead of ending sqb dev ([#2052](https://github.com/sqlstack-io/sqlbuild/issues/2052)) ([1704523](https://github.com/sqlstack-io/sqlbuild/commit/170452317f4044c4536d89e34fbf45d585566b65))
* delete_insert replaces target rows whose unique key holds a NULL ([#2051](https://github.com/sqlstack-io/sqlbuild/issues/2051)) ([8ceb4e8](https://github.com/sqlstack-io/sqlbuild/commit/8ceb4e8ac2fc5385ccc648509853b7e10c040a3b))
* **ui:** Changes page node, job and trigger links stay under the app's base path ([#2050](https://github.com/sqlstack-io/sqlbuild/issues/2050)) ([b90cf63](https://github.com/sqlstack-io/sqlbuild/commit/b90cf63a815dd220e77fa6a68abb672b52fd0ca7))

## [0.319.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.318.0...v0.319.0) (2026-12-07)


### Features

* preview a clone or janitor job on the Plan page exactly as its run will go ([#2037](https://github.com/sqlstack-io/sqlbuild/issues/2037)) ([2ffe697](https://github.com/sqlstack-io/sqlbuild/commit/2ffe697849176e7f707cac45212e3450a2bdc228))
* **ui:** graph cards slide to their new places when folders open and close ([#2044](https://github.com/sqlstack-io/sqlbuild/issues/2044)) ([fd1f873](https://github.com/sqlstack-io/sqlbuild/commit/fd1f8738896775b8b6828caf8a504e388f8c2fd6))


### Bug Fixes

* sqb dev keeps running when it can't read the runs for its feed ([#2043](https://github.com/sqlstack-io/sqlbuild/issues/2043)) ([06f1b9b](https://github.com/sqlstack-io/sqlbuild/commit/06f1b9b9469f3d49dc641d74436944685b3cf088))
* **website:** keep a week of deploys' hashed assets so cached pages load ([#2047](https://github.com/sqlstack-io/sqlbuild/issues/2047)) ([0dd4e1e](https://github.com/sqlstack-io/sqlbuild/commit/0dd4e1eb7347b5c7918e03caac50e58d526c05ca))

## [0.318.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.317.0...v0.318.0) (2026-12-07)


### Features

* turning a paused sensor back on asks to catch up or skip, and new sensors start from now ([#2011](https://github.com/sqlstack-io/sqlbuild/issues/2011)) ([4c849d2](https://github.com/sqlstack-io/sqlbuild/commit/4c849d225bd200ccda3a14917ffdb963d3c6e693))
* **ui:** show clone and janitor runs in their own terms on the run page ([#2040](https://github.com/sqlstack-io/sqlbuild/issues/2040)) ([46b4982](https://github.com/sqlstack-io/sqlbuild/commit/46b498243c066ee05605cc26be84ccb67b99aa47))


### Bug Fixes

* a loader's polars frame with an all-null column loads, on SQLLoad 0.92.1 ([#2041](https://github.com/sqlstack-io/sqlbuild/issues/2041)) ([cf94e49](https://github.com/sqlstack-io/sqlbuild/commit/cf94e49d0b908340f4a5521dbbb8243509c96111))
* a refused request says why, on the client and in the server log ([#2036](https://github.com/sqlstack-io/sqlbuild/issues/2036)) ([cd4ba5a](https://github.com/sqlstack-io/sqlbuild/commit/cd4ba5ac90ced21dade77c1f8174da32aa1e2fa5))

## [0.317.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.316.0...v0.317.0) (2026-12-07)


### Features

* runs that share a local database file open it one at a time ([#2030](https://github.com/sqlstack-io/sqlbuild/issues/2030)) ([c2e914d](https://github.com/sqlstack-io/sqlbuild/commit/c2e914deb0b1c591135e0674978833583b7e41fc))


### Bug Fixes

* node lists sort by byte order on a locale-collated PostgreSQL store ([#2032](https://github.com/sqlstack-io/sqlbuild/issues/2032)) ([df88df4](https://github.com/sqlstack-io/sqlbuild/commit/df88df44f226aa5c7238add2d371d56a657c8f7e))

## [0.316.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.315.0...v0.316.0) (2026-12-07)


### Features

* plan clone and janitor runs without touching the warehouse ([#2026](https://github.com/sqlstack-io/sqlbuild/issues/2026)) ([96cb5ae](https://github.com/sqlstack-io/sqlbuild/commit/96cb5ae5ff99518378ec4a9339f3edae36beccda))


### Bug Fixes

* **ui:** remove the risky-actions warning, SSO mappings tab and location tokens panel ([#2031](https://github.com/sqlstack-io/sqlbuild/issues/2031)) ([dad92a0](https://github.com/sqlstack-io/sqlbuild/commit/dad92a0dabb6107804f5bf1880be3581a2ea7a3a))
* **ui:** show warnings under a role whole, with their icon, and fit a person's roles table ([#2029](https://github.com/sqlstack-io/sqlbuild/issues/2029)) ([f049a63](https://github.com/sqlstack-io/sqlbuild/commit/f049a63d1601cfaa6b8b7f8530069c2f91e082dc))
* **ui:** turn selections off in the demo and close its unrecorded reads ([#2027](https://github.com/sqlstack-io/sqlbuild/issues/2027)) ([a2a6590](https://github.com/sqlstack-io/sqlbuild/commit/a2a6590be011748cb89d86ccf071bbbdead77472))

## [0.315.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.314.0...v0.315.0) (2026-12-07)


### Features

* build on SQLBabel 0.58.0 ([#2008](https://github.com/sqlstack-io/sqlbuild/issues/2008)) ([88edfcd](https://github.com/sqlstack-io/sqlbuild/commit/88edfcd20ca12c0462dc7a532e26cebcfb4095e8))

## [0.314.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.313.1...v0.314.0) (2026-12-07)


### Features

* **ui:** move People, Roles and Audit log into Settings ([#2019](https://github.com/sqlstack-io/sqlbuild/issues/2019)) ([a5ff4bf](https://github.com/sqlstack-io/sqlbuild/commit/a5ff4bfbf79b2bf4ad7df45f224cc073cac7edf6))


### Bug Fixes

* a role selector that selects a loader also grants its loader node ([#2020](https://github.com/sqlstack-io/sqlbuild/issues/2020)) ([2fb0ddf](https://github.com/sqlstack-io/sqlbuild/commit/2fb0ddfe94cebf1ffa934aeb828fb5e7f3a58e2f))
* **ui:** hold the server client to the whole client interface ([#2022](https://github.com/sqlstack-io/sqlbuild/issues/2022)) ([cc2fd65](https://github.com/sqlstack-io/sqlbuild/commit/cc2fd65f71b631f497c924e41d8e7de36ffa426f))
* **ui:** keep a role's source chip inside its column ([#2023](https://github.com/sqlstack-io/sqlbuild/issues/2023)) ([b950bdf](https://github.com/sqlstack-io/sqlbuild/commit/b950bdfa7a578dd51e7d0383751d7b3889123406))

## [0.313.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.313.0...v0.313.1) (2026-12-07)


### Bug Fixes

* a running group run counts each node once, and the runs list follows it live ([#2013](https://github.com/sqlstack-io/sqlbuild/issues/2013)) ([2512417](https://github.com/sqlstack-io/sqlbuild/commit/2512417494a476654eb75b011dedd7f84c2fe044))
* **ci:** take held pull requests and those queued ahead of the release out of the merge queue ([#2014](https://github.com/sqlstack-io/sqlbuild/issues/2014)) ([e618601](https://github.com/sqlstack-io/sqlbuild/commit/e618601fbd508cd2388d209e23d793d0e9a9cabd))
* **ui:** lay out a folder chain of any length ([#2016](https://github.com/sqlstack-io/sqlbuild/issues/2016)) ([a6b5a5f](https://github.com/sqlstack-io/sqlbuild/commit/a6b5a5f29ef4efb6bc28bb869b1e508d32f7c05e))

## [0.313.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.312.0...v0.313.0) (2026-12-07)


### ⚠ BREAKING CHANGES

* an error inside a node no longer stops the build; that node fails and the rest of the build runs.

### Features

* report the rows a load committed before it failed ([#1985](https://github.com/sqlstack-io/sqlbuild/issues/1985)) ([ca8b8c7](https://github.com/sqlstack-io/sqlbuild/commit/ca8b8c7429a50bfe7b6282402384185dc161af44))
* **ui:** record the demo on Snowflake, with a migration, a provider and a sensor ([#2003](https://github.com/sqlstack-io/sqlbuild/issues/2003)) ([9058abb](https://github.com/sqlstack-io/sqlbuild/commit/9058abb6382533f56da73ae14b75257e2f0baef0))


### Bug Fixes

* the triggers list shows a sensor's newest tick, and providers list the sensors and calendars that use them ([#2010](https://github.com/sqlstack-io/sqlbuild/issues/2010)) ([f748fc2](https://github.com/sqlstack-io/sqlbuild/commit/f748fc2ea0de64771577e3de8c10654e904ee4c6))

## [0.312.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.311.0...v0.312.0) (2026-12-07)


### ⚠ BREAKING CHANGES

* build failure codes are now N001-N008; compile codes are unchanged.

### Features

* **ui:** a blocked group member says which failure held it back ([#1992](https://github.com/sqlstack-io/sqlbuild/issues/1992)) ([cd2cf04](https://github.com/sqlstack-io/sqlbuild/commit/cd2cf04ac060ffd89a7427d14a435bca536e25bc))


### Bug Fixes

* a check with a result per batch or phase finishes once, with its worst outcome ([#2002](https://github.com/sqlstack-io/sqlbuild/issues/2002)) ([3ce6720](https://github.com/sqlstack-io/sqlbuild/commit/3ce67205aa352695b9d7614885b06028e321a2a4))
* a model rebuilt unchanged records its build, written at the end of the build ([#2006](https://github.com/sqlstack-io/sqlbuild/issues/2006)) ([9be70de](https://github.com/sqlstack-io/sqlbuild/commit/9be70de62dd1290806c450447d08afc754f714ee))
* the bootstrap says each target's adapter, so a Snowflake target shows the Cost page against a real server ([#2007](https://github.com/sqlstack-io/sqlbuild/issues/2007)) ([5830a65](https://github.com/sqlstack-io/sqlbuild/commit/5830a65a224796c9aa0747509e72c2a50c309f86))
* **ui:** run, group run and model pages fit a 390 px phone ([#2005](https://github.com/sqlstack-io/sqlbuild/issues/2005)) ([b5e67cf](https://github.com/sqlstack-io/sqlbuild/commit/b5e67cf5b7881087df8a436c4cf836ec8961bdf2))

## [0.311.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.310.1...v0.311.0) (2026-12-06)


### ⚠ BREAKING CHANGES

* build failure codes are now N001-N008; compile codes are unchanged.

### Features

* **ui:** a timeline's job and folder rows say their nodes' summed work, and its name column resizes ([#1973](https://github.com/sqlstack-io/sqlbuild/issues/1973)) ([ff8ee2a](https://github.com/sqlstack-io/sqlbuild/commit/ff8ee2a05559e34ad0d3f693cd25fb655047e20e))


### Bug Fixes

* every failed node records an error code, and build failure codes move to N001-N008 ([#1994](https://github.com/sqlstack-io/sqlbuild/issues/1994)) ([803c415](https://github.com/sqlstack-io/sqlbuild/commit/803c4156a6b873fc17403cd046eb0f762519775a))
* **ui:** a node opened by its bare name settles on its key without reading it twice ([#1997](https://github.com/sqlstack-io/sqlbuild/issues/1997)) ([ece9eb5](https://github.com/sqlstack-io/sqlbuild/commit/ece9eb53fdfa219cd6ada77fbd161414e66e8d78))
* **ui:** record the demo again from DuckShop, in one command ([#1990](https://github.com/sqlstack-io/sqlbuild/issues/1990)) ([89e457d](https://github.com/sqlstack-io/sqlbuild/commit/89e457d3a5b0be04c8a48c99c2e16b580b638f40))
* **ui:** the run page's node panel shows a long node and its SQL whole ([#1995](https://github.com/sqlstack-io/sqlbuild/issues/1995)) ([02b836a](https://github.com/sqlstack-io/sqlbuild/commit/02b836a8f36de20d07e124c5aaf63718fe707439))


### Performance Improvements

* **ui:** lay out graphs in a worker, so Expand all never freezes the page ([#1991](https://github.com/sqlstack-io/sqlbuild/issues/1991)) ([800fe65](https://github.com/sqlstack-io/sqlbuild/commit/800fe65027ef0f5afcbe6523f0c40a4ec33a09d3))

## [0.310.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.310.0...v0.310.1) (2026-12-06)


### Bug Fixes

* **ui:** a job run's clock tick no longer passes over its nodes ([#1984](https://github.com/sqlstack-io/sqlbuild/issues/1984)) ([195ac75](https://github.com/sqlstack-io/sqlbuild/commit/195ac75250cd26f194138fa53bb029317940d7ad))
* **ui:** never open a folder because of a loop ([#1983](https://github.com/sqlstack-io/sqlbuild/issues/1983)) ([b3562e8](https://github.com/sqlstack-io/sqlbuild/commit/b3562e83b17f6a66140db463d9bddccc5d022adb))

## [0.310.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.309.0...v0.310.0) (2026-12-06)


### ⚠ BREAKING CHANGES

* an error inside a node no longer stops the build; that node fails and the rest of the build runs.

### Features

* **ui:** show a node's warnings on its run log row ([#1970](https://github.com/sqlstack-io/sqlbuild/issues/1970)) ([6994dba](https://github.com/sqlstack-io/sqlbuild/commit/6994dba628774ff10ab804bcc1d759b8f815c535))


### Bug Fixes

* fail only the node whose own work raises an error ([#1976](https://github.com/sqlstack-io/sqlbuild/issues/1976)) ([597f9c4](https://github.com/sqlstack-io/sqlbuild/commit/597f9c45ee80ea6155e3bebd1176b4ac34453e60))
* **ui:** drop held folders through one step in every graph view ([#1974](https://github.com/sqlstack-io/sqlbuild/issues/1974)) ([d9b6922](https://github.com/sqlstack-io/sqlbuild/commit/d9b6922367304bcc0d9cd2a2fe2638b1b13a426c))

## [0.309.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.308.0...v0.309.0) (2026-12-06)


### Features

* report a node's warnings on node_finished ([#1968](https://github.com/sqlstack-io/sqlbuild/issues/1968)) ([6ce32aa](https://github.com/sqlstack-io/sqlbuild/commit/6ce32aa1a91539b2f4ba8c5281e71518c201af62))
* **ui:** collapse the sidebar into a drawer at phone width ([#1971](https://github.com/sqlstack-io/sqlbuild/issues/1971)) ([3639e77](https://github.com/sqlstack-io/sqlbuild/commit/3639e77fa943e899ce4902cc11f83767f028dbd1))

## [0.308.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.307.0...v0.308.0) (2026-12-06)


### Features

* **ui:** name the version a group run's jobs kept in its skipped-version note ([#1882](https://github.com/sqlstack-io/sqlbuild/issues/1882)) ([3acfcb7](https://github.com/sqlstack-io/sqlbuild/commit/3acfcb78bb9267c6aa62ecbbcbb7a99c66d84ed5))


### Bug Fixes

* name the node a held-back Python node waited on, and block a member only on a real failure ([#1967](https://github.com/sqlstack-io/sqlbuild/issues/1967)) ([47a15f6](https://github.com/sqlstack-io/sqlbuild/commit/47a15f6be4b5b1bdfb7619b838407874fa6ea046))
* report a load node's rows on its finish and run node ([#1969](https://github.com/sqlstack-io/sqlbuild/issues/1969)) ([366ae66](https://github.com/sqlstack-io/sqlbuild/commit/366ae661fdbd6bdc9c474146ccc324be8df8b80d))

## [0.307.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.306.1...v0.307.0) (2026-12-06)


### ⚠ BREAKING CHANGES

* a check on a soft-skipped asset no longer counts as a warning; tooling that counted those warnings sees them as skipped.

### Features

* read failed nodes' errors in batches on the run log ([#1963](https://github.com/sqlstack-io/sqlbuild/issues/1963)) ([4fea3a7](https://github.com/sqlstack-io/sqlbuild/commit/4fea3a7a109c07ea585e38ac88bb0cf3d044d3a2))


### Bug Fixes

* a failed node is always recorded with the reason it failed ([#1962](https://github.com/sqlstack-io/sqlbuild/issues/1962)) ([39f889d](https://github.com/sqlstack-io/sqlbuild/commit/39f889dd1e24cf1d6a05cb73c429024fd2545c3e))
* a run whose nodes skipped themselves succeeds, and a refused finish says why ([#1952](https://github.com/sqlstack-io/sqlbuild/issues/1952)) ([ff8da66](https://github.com/sqlstack-io/sqlbuild/commit/ff8da66d754da5988c360ec1b04f0d9a06be2544))
* skip a check with the asset whose last output stands ([#1960](https://github.com/sqlstack-io/sqlbuild/issues/1960)) ([9807e3d](https://github.com/sqlstack-io/sqlbuild/commit/9807e3dd2683c604faec625366667a3366bedf4c))
* **ui:** Lineage opens only the folders that fit ([#1965](https://github.com/sqlstack-io/sqlbuild/issues/1965)) ([c69c606](https://github.com/sqlstack-io/sqlbuild/commit/c69c606c44f187eaab95dfdaae572832c3aaaa2b))

## [0.306.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.306.0...v0.306.1) (2026-12-06)


### Bug Fixes

* count the models --changed leaves alone as done for the assets that read them ([#1958](https://github.com/sqlstack-io/sqlbuild/issues/1958)) ([b0c0b93](https://github.com/sqlstack-io/sqlbuild/commit/b0c0b93467d04f5f84b981e8d29d65d9361de306))
* report a running loader as its source so a lost worker fails it R013 ([#1933](https://github.com/sqlstack-io/sqlbuild/issues/1933)) ([999cee2](https://github.com/sqlstack-io/sqlbuild/commit/999cee2ddc18d1a7eccf8dcab2fc1d105b8f2adc))

## [0.306.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.305.0...v0.306.0) (2026-12-06)


### ⚠ BREAKING CHANGES

* skip Python nodes a failure holds back, naming the root, from the build's one verdict ([#1956](https://github.com/sqlstack-io/sqlbuild/issues/1956))

### Bug Fixes

* skip Python nodes a failure holds back, naming the root, from the build's one verdict ([#1956](https://github.com/sqlstack-io/sqlbuild/issues/1956)) ([f3c86f8](https://github.com/sqlstack-io/sqlbuild/commit/f3c86f8b9e6b8841df28138f02fed71f3d0e812f))


### Performance Improvements

* **ui:** paint a large run's page in steps, so no task of its first paint reaches 50 ms ([#1943](https://github.com/sqlstack-io/sqlbuild/issues/1943)) ([59d2371](https://github.com/sqlstack-io/sqlbuild/commit/59d2371d68f8348e9d82ec1fcac75c7bc7299238))

## [0.305.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.304.0...v0.305.0) (2026-12-05)


### Features

* blocked group members name their root cause, with an opt-in run_blocked platform event ([#1935](https://github.com/sqlstack-io/sqlbuild/issues/1935)) ([cb69091](https://github.com/sqlstack-io/sqlbuild/commit/cb69091e3aada6a4c4dc69d6785aef31e3c5e856))


### Bug Fixes

* build the lineage graph without a mutable project borrow ([#1954](https://github.com/sqlstack-io/sqlbuild/issues/1954)) ([3d494e0](https://github.com/sqlstack-io/sqlbuild/commit/3d494e0d3b10cf62b7fb40308ad06b8e7dbc8be1))
* hold back every node downstream of a failed one, whatever the selection ([#1950](https://github.com/sqlstack-io/sqlbuild/issues/1950)) ([6906fbe](https://github.com/sqlstack-io/sqlbuild/commit/6906fbefd33de200edb2efdc1901bf959cc81c0c))
* read cursor bounds and row-diff keys as text in each warehouse's own string type ([#1939](https://github.com/sqlstack-io/sqlbuild/issues/1939)) ([c87f350](https://github.com/sqlstack-io/sqlbuild/commit/c87f3504b2cb7da67d604957f21700405eda5e15))

## [0.304.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.303.1...v0.304.0) (2026-12-05)


### Features

* **ui:** list a job group's plan by stage, with waits on hover and the members in its graph ([#1945](https://github.com/sqlstack-io/sqlbuild/issues/1945)) ([5238ac5](https://github.com/sqlstack-io/sqlbuild/commit/5238ac582201529857d428d937fbcf35dc91d61b))

## [0.303.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.303.0...v0.303.1) (2026-12-05)


### Bug Fixes

* plan a job group's members in one runtime call that shares their common work ([#1946](https://github.com/sqlstack-io/sqlbuild/issues/1946)) ([ade4846](https://github.com/sqlstack-io/sqlbuild/commit/ade4846095683a0b16628de7dc2a063622a2b16c))

## [0.303.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.302.0...v0.303.0) (2026-12-05)


### ⚠ BREAKING CHANGES

* a job group whose members select the same node no longer compiles; select each node in one member only.
* read a run page's family of runs as the changes since the version it holds ([#1932](https://github.com/sqlstack-io/sqlbuild/issues/1932))

### Features

* job folders kept per person on the server, and a jobpath: selector ([#1937](https://github.com/sqlstack-io/sqlbuild/issues/1937)) ([6a9499e](https://github.com/sqlstack-io/sqlbuild/commit/6a9499e2117276f8951ed5b5e8c050f9cd51f541))
* read a run page's family of runs as the changes since the version it holds ([#1932](https://github.com/sqlstack-io/sqlbuild/issues/1932)) ([ad1a21e](https://github.com/sqlstack-io/sqlbuild/commit/ad1a21ed8cb8e3157de13cd4fd2b1e6b26b6cfdc))
* refuse a job group whose members build the same node ([#1929](https://github.com/sqlstack-io/sqlbuild/issues/1929)) ([914f01e](https://github.com/sqlstack-io/sqlbuild/commit/914f01e1edbf6dbcc31671772324bba0d653f96d))


### Bug Fixes

* match a load's tables to its sources by the warehouse's identifier rules ([#1909](https://github.com/sqlstack-io/sqlbuild/issues/1909)) ([26bc9fe](https://github.com/sqlstack-io/sqlbuild/commit/26bc9fe8034ffb3f74c6b59e20b88d715a407934))

## [0.302.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.301.1...v0.302.0) (2026-12-05)


### ⚠ BREAKING CHANGES

* an ad-hoc run of job:<group> is refused with S028; run the group instead.

### Bug Fixes

* refuse an ad-hoc build that resolves to a job group with S028 ([#1930](https://github.com/sqlstack-io/sqlbuild/issues/1930)) ([60f945e](https://github.com/sqlstack-io/sqlbuild/commit/60f945e82027dc4888ebd763ef27a563fdc622a1))

## [0.301.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.301.0...v0.301.1) (2026-12-05)


### Performance Improvements

* rebuild only what a live answer changed on the run page ([#1928](https://github.com/sqlstack-io/sqlbuild/issues/1928)) ([290185b](https://github.com/sqlstack-io/sqlbuild/commit/290185bbda8d11da9c0c001720fc58cc8bc90c68))

## [0.301.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.300.0...v0.301.0) (2026-12-05)


### ⚠ BREAKING CHANGES

* read a run page's nodes as the changes since the version it holds ([#1925](https://github.com/sqlstack-io/sqlbuild/issues/1925))
* plan a job group member by member, as its run builds them ([#1922](https://github.com/sqlstack-io/sqlbuild/issues/1922))

### Features

* plan a job group member by member, as its run builds them ([#1922](https://github.com/sqlstack-io/sqlbuild/issues/1922)) ([c7f2acc](https://github.com/sqlstack-io/sqlbuild/commit/c7f2acc28710ee98038c6abed842191a55f7b3c3))
* read a run page's nodes as the changes since the version it holds ([#1925](https://github.com/sqlstack-io/sqlbuild/issues/1925)) ([8147488](https://github.com/sqlstack-io/sqlbuild/commit/8147488863a7eb0f5a999a9b1140f116bc2a637d))

## [0.300.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.299.1...v0.300.0) (2026-12-04)


### Features

* tests and scenarios read unmocked seeds from their CSV files ([#1917](https://github.com/sqlstack-io/sqlbuild/issues/1917)) ([3b984e2](https://github.com/sqlstack-io/sqlbuild/commit/3b984e2528932d9b59ad6d3ac47470e0d29528de))

## [0.299.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.299.0...v0.299.1) (2026-12-04)


### Performance Improvements

* **ui:** format every count with one shared formatter ([#1919](https://github.com/sqlstack-io/sqlbuild/issues/1919)) ([aac9212](https://github.com/sqlstack-io/sqlbuild/commit/aac92127bc5592311ab8b499b6c9fce5c4052b28))

## [0.299.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.298.0...v0.299.0) (2026-12-04)


### ⚠ BREAKING CHANGES

* give functions only the settings of jobs that name them, and list every S027 conflict ([#1911](https://github.com/sqlstack-io/sqlbuild/issues/1911))

### Features

* clone relations concurrently and skip views over older origin tables ([#1896](https://github.com/sqlstack-io/sqlbuild/issues/1896)) ([46429a6](https://github.com/sqlstack-io/sqlbuild/commit/46429a67ee34bd2ecf03025b7ab9d7f6983df341))


### Bug Fixes

* give functions only the settings of jobs that name them, and list every S027 conflict ([#1911](https://github.com/sqlstack-io/sqlbuild/issues/1911)) ([c83ec2e](https://github.com/sqlstack-io/sqlbuild/commit/c83ec2ed047c049ec25499e90d6339bf5f2b0c86))

## [0.298.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.297.4...v0.298.0) (2026-12-04)


### ⚠ BREAKING CHANGES

* **ui:** the selection bar is the one selection on Lineage, jobs and graphs ([#1907](https://github.com/sqlstack-io/sqlbuild/issues/1907))

### Features

* **benchmarks:** time SQLMesh and Bruin on the dense compile benchmark ([#1906](https://github.com/sqlstack-io/sqlbuild/issues/1906)) ([defc883](https://github.com/sqlstack-io/sqlbuild/commit/defc883fca81d048739c3836b3762b5fdbae6c4b))
* **ui:** a standalone scheduler checks in as a server, so the Servers list shows its lease ([#1889](https://github.com/sqlstack-io/sqlbuild/issues/1889)) ([477488a](https://github.com/sqlstack-io/sqlbuild/commit/477488aaa8e251c4165faaf75d4d253bc0ea59be))
* **ui:** the selection bar is the one selection on Lineage, jobs and graphs ([#1907](https://github.com/sqlstack-io/sqlbuild/issues/1907)) ([0d19cd8](https://github.com/sqlstack-io/sqlbuild/commit/0d19cd8837ae3520bdac3b5e07e439e9c07a881e))

## [0.297.4](https://github.com/sqlstack-io/sqlbuild/compare/v0.297.3...v0.297.4) (2026-12-04)


### Performance Improvements

* **ui:** draw only the run timeline rows in view, so every node of a large run is reachable ([#1901](https://github.com/sqlstack-io/sqlbuild/issues/1901)) ([5dc704e](https://github.com/sqlstack-io/sqlbuild/commit/5dc704ebc64ca124585666a1cf1b39048294359e))

## [0.297.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.297.2...v0.297.3) (2026-12-04)


### Bug Fixes

* **ui:** one folder engine, and a compound fallback that keeps every wait and lays out in a tenth of the time ([#1903](https://github.com/sqlstack-io/sqlbuild/issues/1903)) ([745483f](https://github.com/sqlstack-io/sqlbuild/commit/745483fc2c030c6acd457d2e9cb754503999ec43))

## [0.297.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.297.1...v0.297.2) (2026-12-04)


### Bug Fixes

* **ui:** put every source in the first column of node-by-node lineage graphs ([#1900](https://github.com/sqlstack-io/sqlbuild/issues/1900)) ([423438b](https://github.com/sqlstack-io/sqlbuild/commit/423438b84958d2edeaa5446c5ac046277fb0e4d7))

## [0.297.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.297.0...v0.297.1) (2026-12-04)


### Bug Fixes

* **benchmarks:** keep the dbt comparison harness running on current releases ([#1893](https://github.com/sqlstack-io/sqlbuild/issues/1893)) ([8b8ec96](https://github.com/sqlstack-io/sqlbuild/commit/8b8ec9658454da3ea042f89d3b9994d715fa28b1))

## [0.297.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.296.1...v0.297.0) (2026-12-04)


### ⚠ BREAKING CHANGES

* name warehouses per target and resolve warehouse settings by name ([#1877](https://github.com/sqlstack-io/sqlbuild/issues/1877))
* run loads on SQLLoad 0.91.0, which keeps the names a table already has ([#1881](https://github.com/sqlstack-io/sqlbuild/issues/1881))

### Features

* name warehouses per target and resolve warehouse settings by name ([#1877](https://github.com/sqlstack-io/sqlbuild/issues/1877)) ([2f6f90c](https://github.com/sqlstack-io/sqlbuild/commit/2f6f90c7cbaf6c946c08ba0d98dc3f76328b1676))
* record runs pruned before reaching Recall, and warn halfway to the prune date ([#1873](https://github.com/sqlstack-io/sqlbuild/issues/1873)) ([24f8d01](https://github.com/sqlstack-io/sqlbuild/commit/24f8d017c2611c65aa2c418459b7004be05e602f))
* run loads on SQLLoad 0.91.0, which keeps the names a table already has ([#1881](https://github.com/sqlstack-io/sqlbuild/issues/1881)) ([657ec2d](https://github.com/sqlstack-io/sqlbuild/commit/657ec2d0ff2958235b2e1b72a8ec995f408111e9))


### Bug Fixes

* **ui:** a person's pause or turn-on of a trigger shows at once, without waiting for the change feed ([#1891](https://github.com/sqlstack-io/sqlbuild/issues/1891)) ([c191915](https://github.com/sqlstack-io/sqlbuild/commit/c1919151fa04df418f5ce992b2efced0eddc6ef9))

## [0.296.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.296.0...v0.296.1) (2026-12-04)


### Bug Fixes

* an interrupt can no longer leave a logging lock held and hang a stopped build ([#1890](https://github.com/sqlstack-io/sqlbuild/issues/1890)) ([7bd64d2](https://github.com/sqlstack-io/sqlbuild/commit/7bd64d247151f599508424ce6b4be84e9e179ad3))

## [0.296.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.295.1...v0.296.0) (2026-12-04)


### Features

* **ui:** list the servers and the scheduler lease holder on the Locations page ([#1886](https://github.com/sqlstack-io/sqlbuild/issues/1886)) ([eca51db](https://github.com/sqlstack-io/sqlbuild/commit/eca51db93e4ba71e89f7d0bcd1e43f39f52e9a4b))


### Bug Fixes

* **ui:** read live problems once per burst of change signals ([#1884](https://github.com/sqlstack-io/sqlbuild/issues/1884)) ([59960f3](https://github.com/sqlstack-io/sqlbuild/commit/59960f3d2382e374ef8b0962c782269a5ef046b9))

## [0.295.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.295.0...v0.295.1) (2026-12-03)


### Bug Fixes

* **ui:** tag a group job's version against the version its run's jobs started from, and test group-run versions on a real server ([#1879](https://github.com/sqlstack-io/sqlbuild/issues/1879)) ([34d22df](https://github.com/sqlstack-io/sqlbuild/commit/34d22df8fdafeeb57ec19e3d252b44fa394c6f76))

## [0.295.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.294.5...v0.295.0) (2026-12-03)


### Features

* list every node a changed build runs, by why it runs ([#1868](https://github.com/sqlstack-io/sqlbuild/issues/1868)) ([735cc9a](https://github.com/sqlstack-io/sqlbuild/commit/735cc9a549a90b1ceb738510a7f59a1a8323ef86))


### Bug Fixes

* **server:** name why the control database refused connections, and ride out a proxy that closes them ([#1871](https://github.com/sqlstack-io/sqlbuild/issues/1871)) ([8c78bda](https://github.com/sqlstack-io/sqlbuild/commit/8c78bdafdffd7d670f11467a564192f362dc223f))

## [0.294.5](https://github.com/sqlstack-io/sqlbuild/compare/v0.294.4...v0.294.5) (2026-12-03)


### Bug Fixes

* show a run's check results on a real server ([#1870](https://github.com/sqlstack-io/sqlbuild/issues/1870)) ([a4bd114](https://github.com/sqlstack-io/sqlbuild/commit/a4bd114951fa56145944731a836fa9000a89e825))

## [0.294.4](https://github.com/sqlstack-io/sqlbuild/compare/v0.294.3...v0.294.4) (2026-12-03)


### Bug Fixes

* fail plans and republishes whose location stopped reporting ([#1867](https://github.com/sqlstack-io/sqlbuild/issues/1867)) ([9b96642](https://github.com/sqlstack-io/sqlbuild/commit/9b96642d61bbb5d4a23f24292cc719c35fad5f16))

## [0.294.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.294.2...v0.294.3) (2026-12-03)


### Bug Fixes

* keep the server up when the control database rejects its login, and show outages at once ([#1866](https://github.com/sqlstack-io/sqlbuild/issues/1866)) ([aa8ab95](https://github.com/sqlstack-io/sqlbuild/commit/aa8ab950268cbad14486a9ae3dc36b4022bdc7a7))

## [0.294.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.294.1...v0.294.2) (2026-12-03)


### Bug Fixes

* **ui:** count never-built nodes apart on the Overview, with real-server UI tests ([#1861](https://github.com/sqlstack-io/sqlbuild/issues/1861)) ([02b3e22](https://github.com/sqlstack-io/sqlbuild/commit/02b3e2278c0da49649e4bf649e147412afdb98c5))

## [0.294.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.294.0...v0.294.1) (2026-12-03)


### Bug Fixes

* cast a local scenario's models and ref fixtures to their declared types ([#1857](https://github.com/sqlstack-io/sqlbuild/issues/1857)) ([59ce936](https://github.com/sqlstack-io/sqlbuild/commit/59ce936e90f2a2e50ad86a8a0ad976058cd6dd2b))

## [0.294.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.293.0...v0.294.0) (2026-12-03)


### ⚠ BREAKING CHANGES

* a failed critical model no longer stops its job group, and the job detail response no longer has critical_nodes.

### Bug Fixes

* stop cancelling a job group when a critical model fails ([#1860](https://github.com/sqlstack-io/sqlbuild/issues/1860)) ([b74b110](https://github.com/sqlstack-io/sqlbuild/commit/b74b1109d1950dd01f5dcc52ff2d24655f576bae))
* **ui:** Lineage draws large selections that reach outside whole folders, and lists fit their columns ([#1858](https://github.com/sqlstack-io/sqlbuild/issues/1858)) ([3f4d7eb](https://github.com/sqlstack-io/sqlbuild/commit/3f4d7eb1904670f06a8078bf54216a755e7b0185))

## [0.293.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.292.0...v0.293.0) (2026-12-03)


### ⚠ BREAKING CHANGES

* on targets whose models sat outside the target schema, new audit history and pauses go to the own-tables place, and existing rows stay where they were. Upgrade while no build of the target is running.

### Features

* keep audit history, no-relation run records and dynamic pauses in the own-tables place ([#1846](https://github.com/sqlstack-io/sqlbuild/issues/1846)) ([a678440](https://github.com/sqlstack-io/sqlbuild/commit/a678440ebf3eb4fbdba345ebb35db6c2c2b9d59b))
* show what clone and janitor runs did, and rerun them as their job asked ([#1844](https://github.com/sqlstack-io/sqlbuild/issues/1844)) ([9b49197](https://github.com/sqlstack-io/sqlbuild/commit/9b4919726327813dbf85d4a06cdd702c778b49f6))


### Bug Fixes

* compare a local scenario's contract types in the project dialect and report every mismatch ([#1843](https://github.com/sqlstack-io/sqlbuild/issues/1843)) ([b8a4d91](https://github.com/sqlstack-io/sqlbuild/commit/b8a4d9171769dec146c36cf1d5b97cbe09950756))
* start a snapshot key's next version where its last one closed when initial_valid_from is set ([#1850](https://github.com/sqlstack-io/sqlbuild/issues/1850)) ([0d6400a](https://github.com/sqlstack-io/sqlbuild/commit/0d6400a2875fc81e394789229983174f0d6d5017))


### Performance Improvements

* **ui:** pages share each list read until a signal changes it, and the Overview follows a live run in a few reads ([#1848](https://github.com/sqlstack-io/sqlbuild/issues/1848)) ([26eb12d](https://github.com/sqlstack-io/sqlbuild/commit/26eb12da4f05e62599a1c5dba0e35c1eef559822))

## [0.292.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.291.0...v0.292.0) (2026-12-03)


### Features

* **ui:** the Overview's attention panel takes its worst item's tone on its edge ([#1841](https://github.com/sqlstack-io/sqlbuild/issues/1841)) ([993f95e](https://github.com/sqlstack-io/sqlbuild/commit/993f95e07ab63b5d2de930ee51c56b25bea22e07))


### Bug Fixes

* give BigQuery DATE snapshots one validity type with any initial_valid_from ([#1838](https://github.com/sqlstack-io/sqlbuild/issues/1838)) ([5b4f73f](https://github.com/sqlstack-io/sqlbuild/commit/5b4f73fadff31b2ba9ecbdeaa6cee9ea80342f8e))
* keep the previous generation when a Snowflake or ClickHouse full refresh stops after its swap ([#1840](https://github.com/sqlstack-io/sqlbuild/issues/1840)) ([46116d8](https://github.com/sqlstack-io/sqlbuild/commit/46116d83162cbf3024bec8a06bd8a59177d8c77b))

## [0.291.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.290.0...v0.291.0) (2026-12-03)


### ⚠ BREAKING CHANGES

* run clone and janitor ad hoc on the server ([#1834](https://github.com/sqlstack-io/sqlbuild/issues/1834))

### Features

* run clone and janitor ad hoc on the server ([#1834](https://github.com/sqlstack-io/sqlbuild/issues/1834)) ([e22b96c](https://github.com/sqlstack-io/sqlbuild/commit/e22b96c331195d66c8ed738e3e7f248faaf6aa6f))


### Bug Fixes

* read and prune a preserve target's own tables where they live ([#1830](https://github.com/sqlstack-io/sqlbuild/issues/1830)) ([ea6a921](https://github.com/sqlstack-io/sqlbuild/commit/ea6a9210ef2046f97bb3f4dcb85e9834cd9563a7))

## [0.290.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.289.0...v0.290.0) (2026-12-02)


### ⚠ BREAKING CHANGES

* DuckDB and MotherDuck sessions run in UTC whatever the machine's time zone. Model SQL that relied on the local session time zone, such as now(), current_date, casts between TIMESTAMP and TIMESTAMPTZ, or date_trunc on TIMESTAMPTZ, now gives UTC results. To show local time, convert in SQL with AT TIME ZONE. A TimeZone key in a target's settings still replaces UTC for that session.
* clone and janitor jobs run on the server ([#1831](https://github.com/sqlstack-io/sqlbuild/issues/1831))

### Features

* clone and janitor jobs run on the server ([#1831](https://github.com/sqlstack-io/sqlbuild/issues/1831)) ([485f194](https://github.com/sqlstack-io/sqlbuild/commit/485f194fbf13da1cff1b764c11d14c26255f1244))
* run every DuckDB and MotherDuck session in UTC ([#1816](https://github.com/sqlstack-io/sqlbuild/issues/1816)) ([61105e0](https://github.com/sqlstack-io/sqlbuild/commit/61105e0462ded74900286258223b2e9d82b18d14))

## [0.289.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.288.0...v0.289.0) (2026-12-02)


### ⚠ BREAKING CHANGES

* a cursor append model, or a cursor delete_insert model without unique_key or replace_key, whose first build with cursor_inputs writes rows outside the window it loads now fails with R012 instead of losing input rows on the next run. An append model's incremental run that writes a row at or past its window end fails the same way. Fix it by writing the input's cursor unchanged as the model's cursor (keep the other time as a column), or by also filtering the output to the window:

### Features

* refuse immediate-mode cursor first builds with rows outside the window ([#1826](https://github.com/sqlstack-io/sqlbuild/issues/1826)) ([8277ced](https://github.com/sqlstack-io/sqlbuild/commit/8277ced51d492f61f2bf8d39380c6505e5419234))


### Bug Fixes

* find a mixed-case Postgres alias's table on the next build ([#1828](https://github.com/sqlstack-io/sqlbuild/issues/1828)) ([3e40ff4](https://github.com/sqlstack-io/sqlbuild/commit/3e40ff44d351b11f0d73c41d36925679467f9326))

## [0.288.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.287.0...v0.288.0) (2026-12-02)


### ⚠ BREAKING CHANGES

* a cursor append model, or a cursor delete_insert model without unique_key or replace_key, whose first build with cursor_inputs writes rows outside the window it loads now fails with R012 instead of losing input rows on the next run. An append model's incremental run that writes a row at or past its window end fails the same way. Fix it by writing the input's cursor unchanged as the model's cursor (keep the other time as a column), or by also filtering the output to the window:

### Features

* refuse cursor append and delete_insert first builds with rows outside the window ([#1823](https://github.com/sqlstack-io/sqlbuild/issues/1823)) ([b91c8cd](https://github.com/sqlstack-io/sqlbuild/commit/b91c8cdab210bd114572478e6bed3d27a06254ef))
* **server:** a group run's run_failed names its root failures and what each held back ([#1809](https://github.com/sqlstack-io/sqlbuild/issues/1809)) ([dd71a79](https://github.com/sqlstack-io/sqlbuild/commit/dd71a79432479c978746d00089ac9a0859823a14))
* show the effective warehouse and where it came from on locations, connections and runs ([#1798](https://github.com/sqlstack-io/sqlbuild/issues/1798)) ([b22fdaf](https://github.com/sqlstack-io/sqlbuild/commit/b22fdafd917fee115cee13b42dbaa9d8f744d5b3))


### Bug Fixes

* stop a build sent SIGTERM while it records consumed inputs ([#1815](https://github.com/sqlstack-io/sqlbuild/issues/1815)) ([38c1b39](https://github.com/sqlstack-io/sqlbuild/commit/38c1b397f731d630afb24e19cf618bc90a6638c7))
* type a BigQuery timestamp snapshot's run time like its updated_at ([#1813](https://github.com/sqlstack-io/sqlbuild/issues/1813)) ([d32b205](https://github.com/sqlstack-io/sqlbuild/commit/d32b205d99dff0ebeab68b0675ae9d3bf33570b3))

## [0.287.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.286.4...v0.287.0) (2026-12-02)


### ⚠ BREAKING CHANGES

* a fingerprint write that fails after its retries now fails the model, seed or function with R010 instead of logging a warning, even though its relation was built, and the build exits non-zero. Fix the cause, such as a missing grant on the fingerprint table, and run the build again; it rebuilds the node.

### Bug Fixes

* append incrementals keep their earliest rows and read an aliased table's watermark ([#1810](https://github.com/sqlstack-io/sqlbuild/issues/1810)) ([8a4e7fe](https://github.com/sqlstack-io/sqlbuild/commit/8a4e7fe10dfa4c34b9e2b38ac988c86c37e99ce3))
* fail the node when its fingerprint write fails ([#1799](https://github.com/sqlstack-io/sqlbuild/issues/1799)) ([a95d018](https://github.com/sqlstack-io/sqlbuild/commit/a95d018a1bab3f05b3252d6a898eb6f668645ab0))


### Performance Improvements

* speed up the Rust custom rules that fensu runs under its host time limit ([#1814](https://github.com/sqlstack-io/sqlbuild/issues/1814)) ([30373c7](https://github.com/sqlstack-io/sqlbuild/commit/30373c7c48f20585254a49c03003e3044c982431))

## [0.286.4](https://github.com/sqlstack-io/sqlbuild/compare/v0.286.3...v0.286.4) (2026-12-02)


### Bug Fixes

* type a timestamp snapshot's open valid-to like its updated_at ([#1807](https://github.com/sqlstack-io/sqlbuild/issues/1807)) ([e008397](https://github.com/sqlstack-io/sqlbuild/commit/e00839777cc6791028be4f01f3b13c25ebe2186e))

## [0.286.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.286.2...v0.286.3) (2026-12-02)


### Bug Fixes

* match runtime contract types the way compile-time checks do ([#1796](https://github.com/sqlstack-io/sqlbuild/issues/1796)) ([6d15153](https://github.com/sqlstack-io/sqlbuild/commit/6d15153926da268f26004d822733853901acbaf7))
* read BigQuery cursor bounds as STRING instead of VARCHAR ([#1806](https://github.com/sqlstack-io/sqlbuild/issues/1806)) ([659f24a](https://github.com/sqlstack-io/sqlbuild/commit/659f24a7f82b816290dbfff3c77e1ebe821ace03))
* stop --changed rerunning nodes a failed build left unfinished ([#1804](https://github.com/sqlstack-io/sqlbuild/issues/1804)) ([62ddd3f](https://github.com/sqlstack-io/sqlbuild/commit/62ddd3fec8ab589e45bebf37794a73b2a6ccdb88))


### Performance Improvements

* **ui:** a run's page reads each run once, and a group's cost once ([#1803](https://github.com/sqlstack-io/sqlbuild/issues/1803)) ([eb94fdd](https://github.com/sqlstack-io/sqlbuild/commit/eb94fdd92b7a3464f6a42bd4b637e290fa8f2f22))

## [0.286.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.286.1...v0.286.2) (2026-12-02)


### Performance Improvements

* **ui:** Overview, folder view and Checks gestures pass over each node once ([#1801](https://github.com/sqlstack-io/sqlbuild/issues/1801)) ([97dee96](https://github.com/sqlstack-io/sqlbuild/commit/97dee96b83cd66d16a563aee29cf166cfb17a1b9))

## [0.286.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.286.0...v0.286.1) (2026-12-02)


### Bug Fixes

* keep the macro call store when a compiled extension module is loaded ([#1800](https://github.com/sqlstack-io/sqlbuild/issues/1800)) ([07619f7](https://github.com/sqlstack-io/sqlbuild/commit/07619f734bf0ed316dd67bd37b824989bdafcf9a))

## [0.286.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.285.0...v0.286.0) (2026-12-02)


### ⚠ BREAKING CHANGES

* Recall records origin `orchestrated` instead of `integration` for invocations a SQLBuild server launched on a location. Queries that select scheduled builds with origin = 'integration' must add 'orchestrated'.

### Features

* locations copy finished server runs' Recall into the target's store ([#1792](https://github.com/sqlstack-io/sqlbuild/issues/1792)) ([784786c](https://github.com/sqlstack-io/sqlbuild/commit/784786cdd5fa8fb5c752ff57cb1e5940b0adf04f))
* runs a SQLBuild server launches record origin orchestrated ([#1782](https://github.com/sqlstack-io/sqlbuild/issues/1782)) ([327f59e](https://github.com/sqlstack-io/sqlbuild/commit/327f59ecd7838ed9e84d39c618a528951ee4a3c5))


### Bug Fixes

* a run that fails without a stated cause keeps no housekeeping end reason ([#1786](https://github.com/sqlstack-io/sqlbuild/issues/1786)) ([49f4555](https://github.com/sqlstack-io/sqlbuild/commit/49f455588446bab34a94206ad1f97dfe2aab0fc1))
* BigQuery rebuilds a table whose partitioning or clustering changed under immediate promotion ([#1790](https://github.com/sqlstack-io/sqlbuild/issues/1790)) ([3887936](https://github.com/sqlstack-io/sqlbuild/commit/3887936b171366c1ba28cfe34acfae9f8f39d733))
* check a view's columns against its enforced contract once it is created ([#1794](https://github.com/sqlstack-io/sqlbuild/issues/1794)) ([80c17c3](https://github.com/sqlstack-io/sqlbuild/commit/80c17c3fbcc6301e6b2834ec18df50ce1ff9a9c3))
* **ui:** a job attempt that failed before building says where and why ([#1785](https://github.com/sqlstack-io/sqlbuild/issues/1785)) ([dbf0330](https://github.com/sqlstack-io/sqlbuild/commit/dbf0330d4f9d89e34b366b54ae2b1d875de570de))
* **ui:** alerts and root causes say why a run failed, not the worker's end line ([#1795](https://github.com/sqlstack-io/sqlbuild/issues/1795)) ([e9fa37c](https://github.com/sqlstack-io/sqlbuild/commit/e9fa37cc800887d417e6d0498353b6f0094c758f))

## [0.285.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.284.0...v0.285.0) (2026-12-01)


### Features

* **ui:** a selection draws each managed loader with the source it fills ([#1787](https://github.com/sqlstack-io/sqlbuild/issues/1787)) ([91bd164](https://github.com/sqlstack-io/sqlbuild/commit/91bd164944e00b342806a259ca6cf45775283a50))


### Bug Fixes

* kind:loader and loader folders select the managed sources their loaders fill ([#1784](https://github.com/sqlstack-io/sqlbuild/issues/1784)) ([64bbe46](https://github.com/sqlstack-io/sqlbuild/commit/64bbe4649ef5050c9ec248d708c24a3637d8e826))

## [0.284.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.283.0...v0.284.0) (2026-12-01)


### Features

* **ui:** one folder engine and exact selections across Lineage, job and group graphs ([#1781](https://github.com/sqlstack-io/sqlbuild/issues/1781)) ([61199b2](https://github.com/sqlstack-io/sqlbuild/commit/61199b271944034b63e58bc52e837704bf65227f))

## [0.283.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.282.0...v0.283.0) (2026-12-01)


### Features

* a run that fails outside any node says why in run listings ([#1774](https://github.com/sqlstack-io/sqlbuild/issues/1774)) ([be55d97](https://github.com/sqlstack-io/sqlbuild/commit/be55d9754e6fe2a8125f1837f16c46bf7c3d6e4c))


### Performance Improvements

* **ui:** a live group run's update reworks only the jobs it moved ([#1778](https://github.com/sqlstack-io/sqlbuild/issues/1778)) ([178404c](https://github.com/sqlstack-io/sqlbuild/commit/178404c575fba393ccc7d18cb4537f5f253c5c47))

## [0.282.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.281.0...v0.282.0) (2026-12-01)


### ⚠ BREAKING CHANGES

* loads run on SQLLoad 0.90.0, which matches a loader's column keys by source or loaded name ([#1769](https://github.com/sqlstack-io/sqlbuild/issues/1769))
* a group run whose member was cancelled, and that has no failed member, now ends cancelled instead of failed, with a status reason naming each cancel. run_event sensors on the group see CANCELLED rather than FAILED, no failure alert fires for it, and the group's own [retry] does not sweep it. A group run with a failed member still ends failed. A run-mode member now skips the nodes downstream of a cancelled member instead of running them.

### Features

* cancel one member of a running group run, and skip what reads it ([#1767](https://github.com/sqlstack-io/sqlbuild/issues/1767)) ([822ad93](https://github.com/sqlstack-io/sqlbuild/commit/822ad939dd098dd9e1c34cba11ab9f1092582db1))
* loads run on SQLLoad 0.90.0, which matches a loader's column keys by source or loaded name ([#1769](https://github.com/sqlstack-io/sqlbuild/issues/1769)) ([c6cfb7b](https://github.com/sqlstack-io/sqlbuild/commit/c6cfb7b8b7e9de33ea9ec5635564a87ec2fb145f))


### Bug Fixes

* **ui:** a run whose worker goes quiet says so, and carries on ([#1762](https://github.com/sqlstack-io/sqlbuild/issues/1762)) ([143028d](https://github.com/sqlstack-io/sqlbuild/commit/143028d6ec2278a8a7cbb1c91d8f033103d7e67f))
* **ui:** an open folder of jobs draws its subfolders, so every job it counts shows ([#1776](https://github.com/sqlstack-io/sqlbuild/issues/1776)) ([12cbbb4](https://github.com/sqlstack-io/sqlbuild/commit/12cbbb47fc1cc8bac16e1788c497b8aac3de3946))
* **ui:** edges stay off an open folder's header, so a nested folder closes on a click ([#1770](https://github.com/sqlstack-io/sqlbuild/issues/1770)) ([bd2cbb2](https://github.com/sqlstack-io/sqlbuild/commit/bd2cbb219f4b2cde0b638a3ec08f757f5d8b2748))

## [0.281.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.280.0...v0.281.0) (2026-12-01)


### ⚠ BREAKING CHANGES

* a loader that fills a source loads names in snake_case; set naming="source" on @loader to keep the names exactly as yielded.
* per-warehouse table layout blocks in MODEL headers ([#1755](https://github.com/sqlstack-io/sqlbuild/issues/1755))
* run listings (`GET .../runs` on the control and location APIs) no longer include `selection_json`. Read a run's selected nodes from `GET .../runs/{run_id}/nodes`, and list the runs that select a node with `GET .../runs?node=<node key>`.
* on a preserve target, _sqlbuild_resource_costs, query-diff scratch tables and review markers move to loader_schema, or the adapter's default schema. Adapters without one (Snowflake, BigQuery, Databricks) need targets.<name>.loader_schema for a query diff or review, and on Snowflake for every build; otherwise they fail with S105. Cost rows recorded earlier stay in the old preserve schema.
* a `run_event` sensor on a member job with `kinds=[RunEventKind.FAILED]` no longer fires when another member's failure held that member back; add `RunEventKind.BLOCKED` to keep it firing. API clients that match on run status must handle `blocked`. Upgrade the server before publishing a location whose sensors name `blocked`.

### Features

* [@loader](https://github.com/loader) names what it loads in snake_case by default ([#1763](https://github.com/sqlstack-io/sqlbuild/issues/1763)) ([9b67e0f](https://github.com/sqlstack-io/sqlbuild/commit/9b67e0f75eaff9578c08cbf8713e2db5835d38b8))
* a group member held back by another member ends blocked ([#1746](https://github.com/sqlstack-io/sqlbuild/issues/1746)) ([2830204](https://github.com/sqlstack-io/sqlbuild/commit/2830204ab8e4ec8cdea97880dd8a012f61197e29))
* keep SQLBuild's own tables in loader_schema when a target's schema names none ([#1750](https://github.com/sqlstack-io/sqlbuild/issues/1750)) ([de211a4](https://github.com/sqlstack-io/sqlbuild/commit/de211a408d55a3ffdd0d8f998c6416d5654cc4c6))
* per-warehouse table layout blocks in MODEL headers ([#1755](https://github.com/sqlstack-io/sqlbuild/issues/1755)) ([ffb9c82](https://github.com/sqlstack-io/sqlbuild/commit/ffb9c82d94ee7696b1fb032ef6e5020e98c5828e))
* run listings leave out each run's selection; filter by node on the server ([#1756](https://github.com/sqlstack-io/sqlbuild/issues/1756)) ([b96b538](https://github.com/sqlstack-io/sqlbuild/commit/b96b538a5cfe578c64cfb61f8102590fcc06dac0))
* run project Python UDFs in local Snowflake unit tests ([#1744](https://github.com/sqlstack-io/sqlbuild/issues/1744)) ([3211f89](https://github.com/sqlstack-io/sqlbuild/commit/3211f8910ea37e65895cdc7703bff24218250f94))


### Bug Fixes

* a group member skips a load whose producer another member's failure blocked ([#1754](https://github.com/sqlstack-io/sqlbuild/issues/1754)) ([997a374](https://github.com/sqlstack-io/sqlbuild/commit/997a374612e386274877ec01349587cb0a3e2f68))
* a group member whose own run fails ends failed, not blocked ([#1752](https://github.com/sqlstack-io/sqlbuild/issues/1752)) ([2300d55](https://github.com/sqlstack-io/sqlbuild/commit/2300d5578b212c2502052b2b663abb55a4e8e86e))
* a narrowed retry or rerun builds the functions its nodes call ([#1759](https://github.com/sqlstack-io/sqlbuild/issues/1759)) ([ef668e3](https://github.com/sqlstack-io/sqlbuild/commit/ef668e3056bfade1e834b1100ca5d1a1eaa669f2))
* a snapshot rebuild left by a failed full refresh is rebuilt, never published ([#1760](https://github.com/sqlstack-io/sqlbuild/issues/1760)) ([541fc40](https://github.com/sqlstack-io/sqlbuild/commit/541fc40bd0bfd411d5705dc807879dada8888c27))
* refuse an unplaced own-tables build before cloning deferred relations ([#1758](https://github.com/sqlstack-io/sqlbuild/issues/1758)) ([6e30f93](https://github.com/sqlstack-io/sqlbuild/commit/6e30f937a43bb56d9dcfc091f5d3a8242828f976))
* show a lost worker as an error and an unresponsive run as a warning in the run log ([#1765](https://github.com/sqlstack-io/sqlbuild/issues/1765)) ([9c144d0](https://github.com/sqlstack-io/sqlbuild/commit/9c144d09c23147682c3476a4c1c5a7ae5652f127))
* **ui:** a run's folder cards count the nodes it never ran ([#1753](https://github.com/sqlstack-io/sqlbuild/issues/1753)) ([62a909a](https://github.com/sqlstack-io/sqlbuild/commit/62a909a99b6e1efeed86fe7df54a8cec77f8244c))
* **ui:** show never-run nodes, cross-job skip causes and root causes on group runs ([#1738](https://github.com/sqlstack-io/sqlbuild/issues/1738)) ([9b0552d](https://github.com/sqlstack-io/sqlbuild/commit/9b0552d658b6de70164381b63e3a1722d3045a36))


### Performance Improvements

* **ui:** show a live group run's page after one read of its nodes, before its lineage ([#1751](https://github.com/sqlstack-io/sqlbuild/issues/1751)) ([8cd78ca](https://github.com/sqlstack-io/sqlbuild/commit/8cd78ca45f025829b14b3b52c1845e12c30261f6))

## [0.280.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.279.0...v0.280.0) (2026-11-30)


### ⚠ BREAKING CHANGES

* on a preserve target, _sqlbuild_resource_costs, query-diff scratch tables and review markers move to loader_schema, or the adapter's default schema. Adapters without one (Snowflake, BigQuery, Databricks) need targets.<name>.loader_schema for a query diff or review, and on Snowflake for every build; otherwise they fail with S105. Cost rows recorded earlier stay in the old preserve schema.

### Features

* keep SQLBuild's own tables out of a schema named preserve ([#1741](https://github.com/sqlstack-io/sqlbuild/issues/1741)) ([58d0b32](https://github.com/sqlstack-io/sqlbuild/commit/58d0b329d9478f18d67dd7131c4dd64c6c1e6b81))
* **server:** keep runs going through control server and launcher outages ([#1742](https://github.com/sqlstack-io/sqlbuild/issues/1742)) ([db48cb8](https://github.com/sqlstack-io/sqlbuild/commit/db48cb8b98ed213792a2013710b316b3cc6e070a))


### Performance Improvements

* **server:** read a run's statements a page at a time from a cursor ([#1737](https://github.com/sqlstack-io/sqlbuild/issues/1737)) ([22aae29](https://github.com/sqlstack-io/sqlbuild/commit/22aae297b7ab0b3bea7faf122753ded5a99925f9))

## [0.279.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.278.0...v0.279.0) (2026-11-30)


### Features

* build sqlbuild's SQL crates from SQLBabel 0.39.0 ([#1735](https://github.com/sqlstack-io/sqlbuild/issues/1735)) ([a1509e0](https://github.com/sqlstack-io/sqlbuild/commit/a1509e066b1cdc4fbe6c0eab57408edd23f18430))

## [0.278.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.277.0...v0.278.0) (2026-11-30)


### ⚠ BREAKING CHANGES

* a load whose table SQLLoad blocked used to report success with zero rows and now fails with the reason, and window bounds that don't fit a loader's declared cursor type now fail the run before it loads. To upgrade, give --start-cursor/--end-cursor in the cursor's type (dates for a DATE cursor) and fix what the reported reason names.

### Features

* a bounded loader run loads its window in the cursor's type, or fails ([#1723](https://github.com/sqlstack-io/sqlbuild/issues/1723)) ([0c17cc9](https://github.com/sqlstack-io/sqlbuild/commit/0c17cc9be6663f268e1c47bcaafcaa29173a2326))


### Bug Fixes

* a microbatch rebuild left by a failed run is rebuilt, never published ([#1731](https://github.com/sqlstack-io/sqlbuild/issues/1731)) ([9e6eed3](https://github.com/sqlstack-io/sqlbuild/commit/9e6eed33df1f8e77a74c0f6d93d195e258db8678))
* Snowflake SQL tests read expected columns through __ref() and table function calls ([#1736](https://github.com/sqlstack-io/sqlbuild/issues/1736)) ([a9a442f](https://github.com/sqlstack-io/sqlbuild/commit/a9a442f3717ab97bfb040b15989984dc5368d586))
* **format:** keep SQL macro expressions in place across format runs ([#1729](https://github.com/sqlstack-io/sqlbuild/issues/1729)) ([cf1dbd7](https://github.com/sqlstack-io/sqlbuild/commit/cf1dbd78ef6279a5f694af9ac59c4e36e0612ee2))
* **server:** a read stopped at the statement limit fails alone, not as a control database outage ([#1733](https://github.com/sqlstack-io/sqlbuild/issues/1733)) ([9206d30](https://github.com/sqlstack-io/sqlbuild/commit/9206d30dcc687e25292a9190dca76bcc3a1ea167))
* **ui:** nested folder boxes close inside a selected job, and folder cards count waiting nodes ([#1732](https://github.com/sqlstack-io/sqlbuild/issues/1732)) ([75bf4f3](https://github.com/sqlstack-io/sqlbuild/commit/75bf4f33f315aa7995e0a29dc514cb5624f9dc75))

## [0.277.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.276.0...v0.277.0) (2026-11-30)


### ⚠ BREAKING CHANGES

* a cursor delete_insert model (without unique_key or replace_key) or a microbatch model that writes rows whose cursor lies outside the window it loads now fails with R012 instead of silently duplicating or losing them. For example, a model that filters its input on ordered_at but sets cursor to shipped_at:

### Features

* convert local test SQL with SQLBabel 0.39.0 ([#1718](https://github.com/sqlstack-io/sqlbuild/issues/1718)) ([1e9b592](https://github.com/sqlstack-io/sqlbuild/commit/1e9b592644cb653e6ea2eda2e1c2bfb7b1fd5435))
* cursor delete_insert refuses rows outside the window it replaces ([#1721](https://github.com/sqlstack-io/sqlbuild/issues/1721)) ([db50971](https://github.com/sqlstack-io/sqlbuild/commit/db50971444e771ab8ffe915a23489473cb945eed))


### Bug Fixes

* DuckDB subclass adapters read their connection file as a file, not a catalog ([#1714](https://github.com/sqlstack-io/sqlbuild/issues/1714)) ([39cd098](https://github.com/sqlstack-io/sqlbuild/commit/39cd0983b0bce007096719b3c374cfc24d691d8f))


### Performance Improvements

* **server:** read queue groups, version declarations and timeline ticks in batches, and guard read statement counts ([#1716](https://github.com/sqlstack-io/sqlbuild/issues/1716)) ([c8a6ad0](https://github.com/sqlstack-io/sqlbuild/commit/c8a6ad0427f63493f0d9b59b49a6fc203bdae8c0))

## [0.276.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.275.2...v0.276.0) (2026-11-30)


### ⚠ BREAKING CHANGES

* scenario snapshots are gone. To upgrade:
    - delete tests/_scenario_snapshots/;
    - remove [scenario.snapshot_limits] and [scenario.local_type_overrides]
      from sqlbuild_project.toml and local config;
    - remove `sqb scenario capture` and the --sync-snapshots, --refresh,
      --force, --max-snapshot-rows, --max-snapshot-total-rows,
      --max-snapshot-bytes and --max-snapshot-total-bytes flags from scripts
      and CI;
    - rewrite any fixture CTE that reads a warehouse table with plain values
      to keep running it locally, or run that scenario with --run-on
      warehouse or auto.

### Features

* scenarios convert fixture CTEs locally instead of capturing snapshots ([#1708](https://github.com/sqlstack-io/sqlbuild/issues/1708)) ([d20a007](https://github.com/sqlstack-io/sqlbuild/commit/d20a00793572749bfe2f6aa7b5a0a646b748a85c))

## [0.275.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.275.1...v0.275.2) (2026-11-30)


### Performance Improvements

* **ui:** a group run's page reads its version times as it opens, and only those it spans ([#1710](https://github.com/sqlstack-io/sqlbuild/issues/1710)) ([efa3c23](https://github.com/sqlstack-io/sqlbuild/commit/efa3c2308195527d14ca5968e9c97bb40aa7800b))

## [0.275.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.275.0...v0.275.1) (2026-11-30)


### Features

* **ui:** one row per job in a retried group run, a publish marker, and a real-server Rerun test ([#1707](https://github.com/sqlstack-io/sqlbuild/issues/1707)) ([960c0d0](https://github.com/sqlstack-io/sqlbuild/commit/960c0d03af512edcd76e12f6846e9876ac186ece))


### Bug Fixes

* a person's retry of a failed group member resumes what its failure blocked in other members ([#1706](https://github.com/sqlstack-io/sqlbuild/issues/1706)) ([d07c09a](https://github.com/sqlstack-io/sqlbuild/commit/d07c09a83912b59dfee9a57d96699a705800d5d5))
* a person's retry resumes skips held on earlier attempts and in members still running ([#1709](https://github.com/sqlstack-io/sqlbuild/issues/1709)) ([9dec422](https://github.com/sqlstack-io/sqlbuild/commit/9dec422bf324529727aaca9bc201683248e672fa))
* keep incrementals' rows when other models build into another database ([#1703](https://github.com/sqlstack-io/sqlbuild/issues/1703)) ([934fddd](https://github.com/sqlstack-io/sqlbuild/commit/934fdddc43d4ac682db882ad0b5d9bbcec7bd872))
* refuse two resources that write one relation on any target ([#1702](https://github.com/sqlstack-io/sqlbuild/issues/1702)) ([b7de4a0](https://github.com/sqlstack-io/sqlbuild/commit/b7de4a0954e67ab6855e837bcb58ab5ac91b7ce8))

## [0.275.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.274.0...v0.275.0) (2026-11-30)


### Features

* local locations keep each version's files so older-version group members build them ([#1698](https://github.com/sqlstack-io/sqlbuild/issues/1698)) ([b7c32d5](https://github.com/sqlstack-io/sqlbuild/commit/b7c32d5619b3cb4b492e9b74b30e66566f9a94a4))
* **ui:** Rerun on a group run under way retries its failed jobs inside it ([#1697](https://github.com/sqlstack-io/sqlbuild/issues/1697)) ([9ea0fca](https://github.com/sqlstack-io/sqlbuild/commit/9ea0fca6a68ded140b4ad1abe48501ec7f3832f9))


### Performance Improvements

* **ui:** the run page's log no longer rebuilds every line each second, and its scale guard counts work ([#1699](https://github.com/sqlstack-io/sqlbuild/issues/1699)) ([27345b6](https://github.com/sqlstack-io/sqlbuild/commit/27345b6b9c75c342f407f6f8b5f072998deff593))

## [0.274.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.273.0...v0.274.0) (2026-11-30)


### ⚠ BREAKING CHANGES

* group members start on the newest published version unless the group pins one ([#1689](https://github.com/sqlstack-io/sqlbuild/issues/1689))

### Features

* group members start on the newest published version unless the group pins one ([#1689](https://github.com/sqlstack-io/sqlbuild/issues/1689)) ([68a8260](https://github.com/sqlstack-io/sqlbuild/commit/68a826079b18eb40fc995b1050a778b8971c5879))
* retry a failed member job inside its running group run ([#1693](https://github.com/sqlstack-io/sqlbuild/issues/1693)) ([1e16db0](https://github.com/sqlstack-io/sqlbuild/commit/1e16db0fec65ee93aae86b4a501f07ed133d20f1))
* **ui:** show a group run's version policy, the versions its jobs passed over, and stale reads ([#1694](https://github.com/sqlstack-io/sqlbuild/issues/1694)) ([b302b0b](https://github.com/sqlstack-io/sqlbuild/commit/b302b0b94fc10eb1c889cfe220136fd8c407a345))


### Bug Fixes

* **cli:** print background test planning under its phase and keep cursor reads for --verbose ([#1691](https://github.com/sqlstack-io/sqlbuild/issues/1691)) ([f3ec7d7](https://github.com/sqlstack-io/sqlbuild/commit/f3ec7d738611441b0f2dbc7fba85ce2d592462bf))
* run pages read their lineage from each run's pinned snapshot ([#1681](https://github.com/sqlstack-io/sqlbuild/issues/1681)) ([4aa6bb4](https://github.com/sqlstack-io/sqlbuild/commit/4aa6bb43df501261967b6e548092ca22317ceb81))
* **ui:** drop the running-statement strip and show a running node's rows on its timeline row ([#1687](https://github.com/sqlstack-io/sqlbuild/issues/1687)) ([144463b](https://github.com/sqlstack-io/sqlbuild/commit/144463b06f8dcc0a2bfeb7db2aa1943882ef8cb6))
* **ui:** keep a live run's job order while the mouse rests, even when the rows move under it ([#1696](https://github.com/sqlstack-io/sqlbuild/issues/1696)) ([67547c1](https://github.com/sqlstack-io/sqlbuild/commit/67547c1cdf6797654bfa8866772a1170605984ce))


### Performance Improvements

* answer per-node DuckDB catalog lookups without scanning the catalog ([#1688](https://github.com/sqlstack-io/sqlbuild/issues/1688)) ([6cd5706](https://github.com/sqlstack-io/sqlbuild/commit/6cd5706bfc90d81ef10d1031bf6ef5028a0a0c7f))
* answer per-node existence checks from schema listings on Postgres, SQL Server and Databricks ([#1695](https://github.com/sqlstack-io/sqlbuild/issues/1695)) ([d2f93ad](https://github.com/sqlstack-io/sqlbuild/commit/d2f93adb6fcb85b016fce921d6e037961cbd605a))

## [0.273.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.272.0...v0.273.0) (2026-11-29)


### ⚠ BREAKING CHANGES

* name skip causes, group skipped nodes, lean compile output and split build JSON counts ([#1682](https://github.com/sqlstack-io/sqlbuild/issues/1682))

### Features

* a job retries a failed node while the rest of its run goes on ([#1684](https://github.com/sqlstack-io/sqlbuild/issues/1684)) ([4facad4](https://github.com/sqlstack-io/sqlbuild/commit/4facad4ee1e76f546fb3e0c5ff48c4cbbddf9d1c))
* name skip causes, group skipped nodes, lean compile output and split build JSON counts ([#1682](https://github.com/sqlstack-io/sqlbuild/issues/1682)) ([24091b2](https://github.com/sqlstack-io/sqlbuild/commit/24091b285fe58c04aa9211c01d689fdce3df8353))
* **ui:** show which project version each job of a group run started on ([#1683](https://github.com/sqlstack-io/sqlbuild/issues/1683)) ([dceccdd](https://github.com/sqlstack-io/sqlbuild/commit/dceccdd97d6940d5241eea3d574295d645fa941e))


### Bug Fixes

* **ui:** a group run page reads its job runs again only when the set changes, not their order ([#1690](https://github.com/sqlstack-io/sqlbuild/issues/1690)) ([2cfb445](https://github.com/sqlstack-io/sqlbuild/commit/2cfb445291d8f1f32d988237eb567e436ceebd4f))

## [0.272.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.271.0...v0.272.0) (2026-11-29)


### ⚠ BREAKING CHANGES

* calm, honest sqb test and sqb compile output ([#1677](https://github.com/sqlstack-io/sqlbuild/issues/1677))
* runs claim each node they write and wait only for nodes another run holds ([#1676](https://github.com/sqlstack-io/sqlbuild/issues/1676))

### Features

* calm, honest sqb test and sqb compile output ([#1677](https://github.com/sqlstack-io/sqlbuild/issues/1677)) ([7afdc46](https://github.com/sqlstack-io/sqlbuild/commit/7afdc46f4cbafdda487e7b096a33b1ab7c821bbb))
* runs claim each node they write and wait only for nodes another run holds ([#1676](https://github.com/sqlstack-io/sqlbuild/issues/1676)) ([e298f31](https://github.com/sqlstack-io/sqlbuild/commit/e298f31dd7110930e15eb59382e0388965176c8f))
* **ui:** a calmer group run page that shows what runs and why things failed ([#1679](https://github.com/sqlstack-io/sqlbuild/issues/1679)) ([ddd6457](https://github.com/sqlstack-io/sqlbuild/commit/ddd6457761ac2c952a4b79950f4a37d53b2b53c3))


### Bug Fixes

* a worker whose project differs from the pinned snapshot fails its run with the difference ([#1680](https://github.com/sqlstack-io/sqlbuild/issues/1680)) ([4b1eb29](https://github.com/sqlstack-io/sqlbuild/commit/4b1eb2984af6714296de4076f5535d2471ebe6f9))

## [0.271.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.270.0...v0.271.0) (2026-11-29)


### Features

* a rerun over a run still under way freezes its failures and what they block ([#1673](https://github.com/sqlstack-io/sqlbuild/issues/1673)) ([1885368](https://github.com/sqlstack-io/sqlbuild/commit/1885368eaf6a4fc1605a4370824f6d781f2671f3))


### Bug Fixes

* keep local test windows in range and refusals on project files ([#1666](https://github.com/sqlstack-io/sqlbuild/issues/1666)) ([1b0a618](https://github.com/sqlstack-io/sqlbuild/commit/1b0a6184a09f3969223f1ad32c6ab311e98d3097))

## [0.270.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.269.0...v0.270.0) (2026-11-29)


### ⚠ BREAKING CHANGES

* one plan page, where reruns are selections within their runs ([#1668](https://github.com/sqlstack-io/sqlbuild/issues/1668))

### Features

* one plan page, where reruns are selections within their runs ([#1668](https://github.com/sqlstack-io/sqlbuild/issues/1668)) ([652f32d](https://github.com/sqlstack-io/sqlbuild/commit/652f32dddc89ad305c9f11fd3f6d60a99fcf4225))

## [0.269.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.268.0...v0.269.0) (2026-11-29)


### Features

* check rows and match counts from a real server ([#1664](https://github.com/sqlstack-io/sqlbuild/issues/1664)) ([b2dbbf9](https://github.com/sqlstack-io/sqlbuild/commit/b2dbbf9dc8e42521a98b34ffc79928b15062349d))


### Bug Fixes

* one Ctrl+C always stops parallel discovered steps ([#1665](https://github.com/sqlstack-io/sqlbuild/issues/1665)) ([a626079](https://github.com/sqlstack-io/sqlbuild/commit/a62607912b620435084ec70a1edb07e752b5c87b))

## [0.268.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.267.0...v0.268.0) (2026-11-29)


### ⚠ BREAKING CHANGES

* loads run after the nodes their depends_on names ([#1660](https://github.com/sqlstack-io/sqlbuild/issues/1660))

### Features

* loads run after the nodes their depends_on names ([#1660](https://github.com/sqlstack-io/sqlbuild/issues/1660)) ([255c5e2](https://github.com/sqlstack-io/sqlbuild/commit/255c5e2573418472504287b83faa8884478701c0))
* report PostgreSQL and SQL Server table rows after a full rebuild ([#1662](https://github.com/sqlstack-io/sqlbuild/issues/1662)) ([811d002](https://github.com/sqlstack-io/sqlbuild/commit/811d0028c0a46860618533bc8c5b548d81fb5c92))

## [0.267.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.266.0...v0.267.0) (2026-11-29)


### Features

* group run page: one tree of jobs, folders and nodes, and reads only what it shows ([#1655](https://github.com/sqlstack-io/sqlbuild/issues/1655)) ([f0148ab](https://github.com/sqlstack-io/sqlbuild/commit/f0148abf4695e3da1886744a0c7baabc2a870c43))
* report a Databricks table's rows after a full rebuild ([#1661](https://github.com/sqlstack-io/sqlbuild/issues/1661)) ([ca50857](https://github.com/sqlstack-io/sqlbuild/commit/ca50857a954a90fceab5e0b22f7d31a291fe6585))


### Bug Fixes

* check and read person run output, sensors and republishes in one read transaction ([#1659](https://github.com/sqlstack-io/sqlbuild/issues/1659)) ([91aca54](https://github.com/sqlstack-io/sqlbuild/commit/91aca54254576f782e6470ddc5c8c88f72e44c25))
* run page counts only what it has read, counts jobs and nodes apart, and counts what the graph draws ([#1658](https://github.com/sqlstack-io/sqlbuild/issues/1658)) ([a7d6674](https://github.com/sqlstack-io/sqlbuild/commit/a7d6674a44d46d824f08438e422229220aaa43ce))

## [0.266.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.265.1...v0.266.0) (2026-11-28)


### ⚠ BREAKING CHANGES

* loads at scale: cursor windows, physical tables, default precision, typed loader context ([#1650](https://github.com/sqlstack-io/sqlbuild/issues/1650))

### Features

* add DuckShop Scale, a production-sized DuckDB project for UI scale work ([#1653](https://github.com/sqlstack-io/sqlbuild/issues/1653)) ([e8d002a](https://github.com/sqlstack-io/sqlbuild/commit/e8d002a9ea4ff9cd07090f915f509bdbb22c5162))
* loads at scale: cursor windows, physical tables, default precision, typed loader context ([#1650](https://github.com/sqlstack-io/sqlbuild/issues/1650)) ([24ada99](https://github.com/sqlstack-io/sqlbuild/commit/24ada9931facffc7685ac0eca86df92d233d01fb))


### Bug Fixes

* answer person reads in read transactions, beside writers ([#1652](https://github.com/sqlstack-io/sqlbuild/issues/1652)) ([8984fee](https://github.com/sqlstack-io/sqlbuild/commit/8984fee7a1b923488089a3b499c05d95b2e58e3e))
* **server:** read a run's statements from its own events, not the whole history ([#1651](https://github.com/sqlstack-io/sqlbuild/issues/1651)) ([2e155e7](https://github.com/sqlstack-io/sqlbuild/commit/2e155e7dcd6b05f38bb5c9bec9b3ef66345cf765))

## [0.265.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.265.0...v0.265.1) (2026-11-28)


### Bug Fixes

* reload only what changed while a run is under way ([#1648](https://github.com/sqlstack-io/sqlbuild/issues/1648)) ([7b9ff6f](https://github.com/sqlstack-io/sqlbuild/commit/7b9ff6f9ce13583b5eb4a4e5ab96cc3fa7b1e6c3))

## [0.265.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.264.0...v0.265.0) (2026-11-28)


### ⚠ BREAKING CHANGES

* sqlbuild.dbt is removed; import jinja and override from sqlbuild.macros.

### Features

* sqlbuild.dbt is now sqlbuild.macros ([#1645](https://github.com/sqlstack-io/sqlbuild/issues/1645)) ([f21d215](https://github.com/sqlstack-io/sqlbuild/commit/f21d215db173844a3b5928c5c66934bd538220c4))

## [0.264.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.263.1...v0.264.0) (2026-11-28)


### Features

* add sqlbuild.dbt for Python macros converted from dbt ([#1642](https://github.com/sqlstack-io/sqlbuild/issues/1642)) ([7153c0e](https://github.com/sqlstack-io/sqlbuild/commit/7153c0eca649c0255b6d6e1a05da32d2c35d9d37))
* decide location health on the server and show it calmly ([#1640](https://github.com/sqlstack-io/sqlbuild/issues/1640)) ([084e95f](https://github.com/sqlstack-io/sqlbuild/commit/084e95f6a0116c5e2665e9ff8b46b25f201fd3bc))

## [0.263.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.263.0...v0.263.1) (2026-11-28)


### Bug Fixes

* keep every wheel under PyPI's file size limit ([#1638](https://github.com/sqlstack-io/sqlbuild/issues/1638)) ([043a4a1](https://github.com/sqlstack-io/sqlbuild/commit/043a4a127f276af227d2ac4d885901465291481f))


### Performance Improvements

* cut cold compile allocator, scanner and header work ([#1636](https://github.com/sqlstack-io/sqlbuild/issues/1636)) ([4fcc225](https://github.com/sqlstack-io/sqlbuild/commit/4fcc225f9b6bb8e122cb6970de03e21cf55dbf2c))

## [0.263.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.262.0...v0.263.0) (2026-11-28)


### ⚠ BREAKING CHANGES

* @loader runs on SQLLoad's engine through SQLBuild's warehouse connections (SQLLoad 0.89.1, pyo3 0.29)
* loads and @loader run on SQLLoad, local tests allow known differences, readable test output, live logs and a server that survives a republish ([#1632](https://github.com/sqlstack-io/sqlbuild/issues/1632))

### Features

* [@loader](https://github.com/loader) runs on SQLLoad's engine through SQLBuild's warehouse connections (SQLLoad 0.89.1, pyo3 0.29) ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* [testing.local] allow and tests/overrides/ in local unit tests and scenarios (SQLQuack 0.25.0) ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* a sources file's load: block, checked by SQLLoad at compile; a load is a graph node its sources depend on ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* loads and [@loader](https://github.com/loader) run on SQLLoad, local tests allow known differences, readable test output, live logs and a server that survives a republish ([#1632](https://github.com/sqlstack-io/sqlbuild/issues/1632)) ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **load:** warehouse-native declared types pass to SQLLoad as native("...") ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* on_schema_change on loaded sources, ctx.http for loaders, ctx.loader_connection ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* readable sqb test and sqb scenario test output ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))


### Bug Fixes

* **analysis:** a declared ClickHouse BIGINT matches the Nullable(Int64) the warehouse lists ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **clickhouse:** cursor bounds of an empty table are NULL, so incremental models no longer replan from 1970 ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **load:** one-table files loads pass their source's declared types to SQLLoad ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **planner:** a ClickHouse Nullable column is the type its model infers, not a schema change ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **platform:** skip stored events webhooks and sensors can't read, list them as dismissible problems ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **progress:** phase lines and names print in full when output isn't a terminal ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **python-nodes:** send ctx.log lines while the node runs ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **scenario:** compile local and auto scenario runs in the project's dialect ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **server:** read snapshots within a memory budget, keep slow work off the accept loop, and cut off stuck control database sessions ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **test:** names, errors and notes in full when output isn't a terminal ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))
* **ui:** update a location's health, check-in and warehouse sync live ([5addf4d](https://github.com/sqlstack-io/sqlbuild/commit/5addf4dccb85f83096d0088a93be8e19ef6c37f8))

## [0.262.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.261.0...v0.262.0) (2026-11-26)


### ⚠ BREAKING CHANGES

* a run with any failure is failed; the partial outcome and RunEventKind.PARTIAL are removed
* unit tests and scenarios run locally in DuckDB when SQLQuack can convert them (--run-on auto|local|warehouse), falling back to the warehouse otherwise
* runs say what failed and how to rerun it, unit tests run locally in DuckDB, health that works through outages ([#1628](https://github.com/sqlstack-io/sqlbuild/issues/1628))

### Features

* a run with any failure is failed; the partial outcome and RunEventKind.PARTIAL are removed ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* a singular audit whose reads the target doesn't have is not run, counted on its own, instead of failing the job ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* audit:, run:, failed: and skipped: selectors in plan, build, test, audit and check, from local history or a server ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* failing event sinks, webhooks and run-history syncs are attention items ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* **location:** run-history sync retries within a minute and never stops for an unreached warehouse ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* run_failed events and alerts carry the run URL, the run-level error, failed audits with their warehouse error, duration, trigger and counts ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* runs say what failed and how to rerun it, unit tests run locally in DuckDB, health that works through outages ([#1628](https://github.com/sqlstack-io/sqlbuild/issues/1628)) ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* **server:** name the control database's real cause, and health that answers without it (/livez, /api/health, /status) ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* the rerun page runs its selection as sqb build, with no hidden rerun state ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* the run page leads with what failed, one text filter for the log, quieter header and Details drawer ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* **ui:** health and outages in the shell, a public Status page ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* unit tests and scenarios run locally in DuckDB when SQLQuack can convert them (--run-on auto|local|warehouse), falling back to the warehouse otherwise ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))


### Bug Fixes

* an audit whose query couldn't run keeps the warehouse's error ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* **cli:** an audit that isn't run shows only its NOT RUN row ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* **cli:** the plan line leaves out zero counts ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* Started execution is published before the Python phase, and no warehouse connection opens when the SQL phase has nothing to run ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))
* **worker:** sqb audit reports a singular audit under its own check ([49b4934](https://github.com/sqlstack-io/sqlbuild/commit/49b49346f6738409a899b883cff3e2f929dce8ff))

## [0.261.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.260.0...v0.261.0) (2026-11-25)


### ⚠ BREAKING CHANGES

* the server alone computes a location's health state, and serves it
* failing locations impossible to miss, cursor windows per model, folder roots in the UI ([#1625](https://github.com/sqlstack-io/sqlbuild/issues/1625))
* location health and planning report failures they used to hide.

### Features

* a failing location shows a banner on every page, a "Location failing" item on the Overview, its state on the Locations pages, and a location_failing platform event ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* failing locations impossible to miss, cursor windows per model, folder roots in the UI ([#1625](https://github.com/sqlstack-io/sqlbuild/issues/1625)) ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* the server alone computes a location's health state, and serves it ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))


### Bug Fixes

* a full build binds cursor intrinsics to the whole cursor range instead of refusing ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* a location that can't get its next generation number reports a failed load ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* clamp an explicit cursor window to each model's cursor_start ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* **cli:** a crashed discovered-set check discovers again, so its failure is reported ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* **cli:** keep publication records off sqb dev's stdout ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* **cli:** report starting until a restarted location's own first load finishes ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* compute one build status per node on the server and render it on every page ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* **deps:** upgrade to SQLQuack 0.23.1 and SQLClean 0.12.1 ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* fail plans at once with the load error when a location can't load the current code ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* one model's planning error no longer fails the whole plan ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* order a location's load reports by arrival, so a later publication clears earlier failures ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* resolve job and sensor selectors at compile, as a location does when it publishes ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* **server:** name cost folders as the catalog does and offer only selectable path folders ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* **ui:** group the catalog and overview by folders below sql/ and python/nodes/ ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))
* **ui:** make each Cost drill one navigation, so Back right after drilling goes up ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))


### Tests

* fix the duckshop benchmarks for SQLClean 0.12 findings and the sql/ layout, and stale tests for the new health shape ([e68d409](https://github.com/sqlstack-io/sqlbuild/commit/e68d409d4563f96987425d7d745d04287f80ff4e))

## [0.260.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.259.0...v0.260.0) (2026-11-24)


### ⚠ BREAKING CHANGES

* sql/ and python/ project layout, the Cost page and Snowflake prices, SQLQuack 0.23.0 ([#1620](https://github.com/sqlstack-io/sqlbuild/issues/1620))
* projects must move to the new layout.

### Features

* **cost:** price Snowflake cost from usd_per_credit, else the rate sheet, else the list price, recorded per run with its source ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **layout:** D018 rejects entries outside the layout; extra_paths lists anything kept on purpose ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **layout:** sql/ holds models, seeds, sources, schemas, macros, functions, enums, constants, audits and hooks; python/ holds nodes/, providers/, event_sinks/, materializations/ and adapters/ ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **python-nodes:** D011 requires each node in the file named for its kind ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **python:** loaders depend on a job or a tag like assets ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **runs:** a worker's preparation shows as phase events with durations ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **runs:** each output line keeps the time the worker read it ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* sql/ and python/ project layout, the Cost page and Snowflake prices, SQLQuack 0.23.0 ([#1620](https://github.com/sqlstack-io/sqlbuild/issues/1620)) ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **ui:** a 7-day cost card on the Overview, and idle jobs folded in Activity ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **ui:** frame a job's discovered sets and name discovered nodes by their step ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **ui:** graph cards drawn in stages, without the kind word, in IBM Plex Mono ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **ui:** the Cost page, a selection's query cost by job and folder down to each model ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))


### Bug Fixes

* **discovery:** an item depending on an unknown tag fails only its own set ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **event-sinks:** a provider teardown that raises shows in the export warning ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **snowflake:** a missing schema's listing reads as empty, not as a failed query ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **ui:** connections one row per target, one job row height, job concurrency as facts, and copy over plain HTTP ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **ui:** one-row selection bar without "Reads as", and expandable rows with a hover state ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))
* **ui:** run-level events named plainly: Worker ready, no "run run" ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))


### Build System

* release wheels use 16 codegen units ([9ca9327](https://github.com/sqlstack-io/sqlbuild/commit/9ca9327c261b4137aa8801e09724e8579f7de9ad))

## [0.259.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.258.0...v0.259.0) (2026-11-23)


### ⚠ BREAKING CHANGES

* discovered nodes, run output and node results, service accounts and republish
* **deploy:** This release changes the control store, the location and worker protocol, Python nodes, reruns and command output.
    - Upgrade: the server, its schedulers, every location and every worker must run this release. Work polls require `scope`, a location's publication request carries `generation`, `rediscover`, `previous` and `seed`, and a run's execution always carries `discovered`.
    - Control store: migrations 0006 to 0009 add node results, the run output index, a snapshot's discovered document and service accounts.
    - Run page: it has no rerun buttons. Plan these opens the plan page for the selection, and running that plan starts a new run with its own `ctx.root_run_id`. To resume a run, rerun it from failure in the Runs list or with `sqb admin rerun-run --from-failure`, which keep its `ctx.root_run_id`.
    - Reruns: rerun from failure, and automatic retries of runs nobody cancelled, include cancelled nodes as well as failed, skipped and unreached ones.
    - Python nodes: `ctx.log` is a logger; use `ctx.log.info`, `ctx.log.warning` or `ctx.log.error`.
    - Discovered nodes: a @discover function that returns no items fails its set, which keeps its last good items. Providers used by steps of a set with `max_parallel` must be thread-safe, and new SQL waits while those steps run. On in-memory DuckDB, MotherDuck or SQLite targets the items run one at a time.
    - Cancels: a cancel waits 5 seconds for discovered steps still running, then records them cancelled and exits without tearing down the providers they may still use, and a sink's forced close leaves them open too.
    - Ctrl+C: a command interrupted by Ctrl+C prints `error: interrupted (Ctrl+C)` and exits with 130, instead of a KeyboardInterrupt traceback and death by SIGINT.
    - sqb plan: a missing provider secret no longer fails it with D012. It lists what the secret stops under Can't run and in `cant_run`, and no longer prints the note naming providers allowed to miss their secrets.
    - sqb admin: it prints JSON only with `--json`; add it to scripts that parse its output.
    - Run output: with a SQLite control database it is kept in `output` beside the database; with PostgreSQL in the service user's state folder (`$XDG_STATE_HOME/sqlbuild/output` or `~/.local/state/sqlbuild/output`). Set `[output] store` to keep it on a persistent volume, in the same change as the upgrade, as earlier releases refuse an `[output]` section.

### Features

* **admin:** sqb admin prints one line naming what it did, and JSON with --json ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **dev:** sqb dev accepts named hosts with --allow-host and a listen address with --host ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* discovered nodes, run output and node results, service accounts and republish ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **location:** republish a served location on request, with sqb location republish, the API or the UI, and read its discovered sets back ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **python-nodes:** discovered nodes, with [@discover](https://github.com/discover) and [@asset](https://github.com/asset)(for_each=...), run in parallel up to max_parallel ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **runs:** keep run output in a local or S3 output store, with paged, searchable and downloadable reads, a per-run byte cap and retention ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **runs:** record what each run node did: table rows, progress, no-change reason and not run ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **server:** service accounts with sqbk_ API keys, managed with sqb admin and in the UI ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **ui:** the run page shows each node's rows, checks, logged lines and output, and plans a selection with Plan these ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))


### Bug Fixes

* **cli:** Ctrl+C stops any command at any point, including at a sign-in prompt, with exit code 130 ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **compiler:** keep an expansion from opening or extending a comment ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **deploy:** the server image and compose.yml keep run output on a volume ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **dev:** sqb dev doesn't republish when a run writes its output inside the project ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **discovery:** a discovered item that names a node the project lacks fails only its own set ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **plan:** sqb plan plans as usual when a provider secret is missing and lists what can't run ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **runs:** keep error and diagnostic text without NUL, or redacted, so PostgreSQL stores it ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **secrets:** give advice that fits the command when a provider secret is missing ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **sensors:** an unreadable stored tick no longer fails the sensor page or trigger list, and manual builds send check events ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))
* **triggers:** pause or resume a schedule whose job can't be read, with trigger.toggle on every node of its target ([a5059af](https://github.com/sqlstack-io/sqlbuild/commit/a5059af348eb97fa339824c66783e50e79d5ff76))

## [0.258.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.257.0...v0.258.0) (2026-11-22)


### ⚠ BREAKING CHANGES

* sensors as functions, provider secrets and a reworked sqb dev ([#1615](https://github.com/sqlstack-io/sqlbuild/issues/1615))
* **deps:** This release changes sensors, provider settings, sqb dev, the control API and custom Rules.
    - Sensors: `@sensor(description=..., when=...)` is always a decorator on the function it runs. The `sensor(..., run=...)` form, `run=` and the positional name are removed. The sensor is named after the function (or `name=`), returns `RunRequest(job=...)`, and its `SensorContext` carries `event`. Every sensor needs a serving location.
    - Sensors: migration 0005 deletes old-form sensors' tick history and pending work, hides them until their location publishes again, and makes run keys unique per job.
    - Provider settings: a default `.env` the parser rejects fails every command with exit 1. A provider field without a default counts as a required secret, whatever its type. Secret-typed fields with a default no longer appear in `sqb debug`.
    - Location health: reports require the provider list, so the server rejects a report from an older location.
    - Ad-hoc runs: run requests and plan work carry the named job's settings. An older location refuses those plans and runs such builds without the job's settings.
    - Job concurrency: a published job's `resolved_concurrency` is `{limit}`. Its `source` and the `ConcurrencySource` schema are removed, and `sqb build --verbose` no longer names the source. Until a location publishes again, its job pages, group runs and ad-hoc runs fail.
    - sqb dev: stopping cancels runs in flight, which can take up to 30 seconds. A second Ctrl+C or Ctrl+\ forces the stop. Ctrl+Z is unsupported. Exit statuses are 0 for q, 130 for Ctrl+C, 143 for SIGTERM, 129 for SIGHUP, 2 when it didn't start (including a failed first warehouse connection) and 1 when a service failed after it was ready.
    - sqb dev: plain output uses the live screen's step, problem and event lines. NO_COLOR only turns colour off; use --plain for plain output. Typed sign-in input isn't echoed.
    - sqb server: local workers run in their own process groups. A terminal's Ctrl+C reaches only the server, which stops them, and SIGHUP stops the server and scheduler like SIGTERM.
    - Custom Rules: the syntax tree's kinds are snake_case, such as `cte`, `join`, `subquery` and `star`, `nodes(kind=...)` matches them exactly, and clause nodes are new parents of their contents.
    - SQLClean: PostgreSQL, BigQuery and Databricks SQL nested more than 512 levels is reported as rules-unevaluated.

### Features

* **dev:** rework the sqb dev terminal, with prompt stops and full errors ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **location:** resume dynamic models whose build went silent after each completed sync ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **providers:** load provider settings from the project .env and stop runs that miss required secrets before they reach the warehouse ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **rules:** add clause nodes to the custom-rule syntax tree ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* sensors as functions, provider secrets and a reworked sqb dev ([#1615](https://github.com/sqlstack-io/sqlbuild/issues/1615)) ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **sensors:** sensors are decorated functions, with operator skip, a trial command, masked provider secrets and per-sensor failure isolation ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **server:** apply a job's settings and permissions to ad-hoc builds and plan previews that name it ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **ui:** add people who sign in with passwords, edit roles inline, title every page and quiet the lineage hover ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))


### Bug Fixes

* **format:** format models whose whole body is one macro call on Snowflake ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **functions:** let Rules read partitioned Python table function calls ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **scheduler:** isolate unreadable snapshots, triggers and requests so each fails on its own ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **test:** test a function's current code or fail with T006, and read a partitioned call's fixture once ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **ui:** draw a plan's graph and fit the Checks list ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))
* **worker:** refuse a run request the worker can't fully read and keep the JSON report out of run output ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))


### Performance Improvements

* **ui:** share and revalidate one check list per location ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))


### Build System

* **deps:** pin SQLQuack 0.22.1 and SQLClean 0.11.1 ([061df0f](https://github.com/sqlstack-io/sqlbuild/commit/061df0fb09a7b8f1c10f0be089d3f5d406b8d7aa))

## [0.257.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.256.0...v0.257.0) (2026-11-21)


### ⚠ BREAKING CHANGES

* replace @task with @asset as the one Python node ([#1611](https://github.com/sqlstack-io/sqlbuild/issues/1611))

### Features

* replace [@task](https://github.com/task) with [@asset](https://github.com/asset) as the one Python node ([#1611](https://github.com/sqlstack-io/sqlbuild/issues/1611)) ([0368994](https://github.com/sqlstack-io/sqlbuild/commit/036899446446ea9aec7a0b0e0144b1f56066070c))

## [0.256.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.255.0...v0.256.0) (2026-11-20)


### ⚠ BREAKING CHANGES

* a published job's `resolved_concurrency` is now `{limit}`. Its `source` field and the `ConcurrencySource` schema are removed from the control API, and `sqb build --verbose` no longer names the setting the concurrency came from. Control store migration 0004 removes the field from each stored job definition. Let queued and running runs finish, or cancel them, before upgrading: a group run or retry pinned to a snapshot published by an earlier release fails with `jobs: unknown field 'source'` and stops the scheduler. After upgrading the server, restart every location so each publishes its project again.

### Features

* Python table functions on Snowflake ([#1610](https://github.com/sqlstack-io/sqlbuild/issues/1610)) ([6352fa6](https://github.com/sqlstack-io/sqlbuild/commit/6352fa6cf21137293d69cbe85f21c9dd3a63f081))
* remove the concurrency source label ([#1607](https://github.com/sqlstack-io/sqlbuild/issues/1607)) ([0707d18](https://github.com/sqlstack-io/sqlbuild/commit/0707d18171e9b56c8f96d7e5253aa8d99d4f835e))

## [0.255.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.254.0...v0.255.0) (2026-11-19)


### ⚠ BREAKING CHANGES

* **plan:** plan requests (POST .../targets/{target}/plans) and plan location work now require a fresh field. Clients must send "fresh": false or true, and servers and locations must be upgraded together; a location from an earlier release rejects plan work from this server.

### Performance Improvements

* **plan:** faster plan previews and reuse of identical plans ([#1604](https://github.com/sqlstack-io/sqlbuild/issues/1604)) ([c0dbd13](https://github.com/sqlstack-io/sqlbuild/commit/c0dbd13364b0921ca54118f56a18a5d1f9b98624))

## [0.254.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.253.0...v0.254.0) (2026-11-19)


### Features

* **plan:** will-run / won't-run summary and a clearer Renames section ([#1602](https://github.com/sqlstack-io/sqlbuild/issues/1602)) ([d715c7e](https://github.com/sqlstack-io/sqlbuild/commit/d715c7ebd6f33577b287fff99a67b26aa003cd3f))

## [0.253.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.252.1...v0.253.0) (2026-11-19)


### ⚠ BREAKING CHANGES

* **jobs:** a job or job group file that still uses [on_failure], retries or retry_delay_seconds now fails to compile with an unknown-key error. Rename [on_failure] to [retry], replace retries = N with attempts = N + 1, and rename retry_delay_seconds to delay_seconds.

### Features

* **jobs:** apply named jobs' settings to the nodes they select ([#1597](https://github.com/sqlstack-io/sqlbuild/issues/1597)) ([559dda5](https://github.com/sqlstack-io/sqlbuild/commit/559dda5c91754582d88420ad023427f0edbbe943))

## [0.252.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.252.0...v0.252.1) (2026-11-19)


### Bug Fixes

* **analysis:** one 256 function-call depth for Polyglot and SQLQuack's shared parsers ([#1596](https://github.com/sqlstack-io/sqlbuild/issues/1596)) ([e4276d1](https://github.com/sqlstack-io/sqlbuild/commit/e4276d149ce8e1378c800874cb2d1de78b0e7a41))

## [0.252.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.251.0...v0.252.0) (2026-11-19)


### ⚠ BREAKING CHANGES

* **build:** `materialized maintained`, `[maintained]`, `pause_maintained` and `--ignore-maintained-grace` are no longer accepted; use `materialized dynamic`, `[dynamic]`, `pause_dynamic` and `--ignore-dynamic-grace`. The materialization is part of a model's version identity, so each existing model is recreated once, with a full recompute, by its first build after the rename. Builds record pauses in `_sqlbuild_dynamic_pauses` and no longer read `_sqlbuild_maintained_pauses`: let builds on the previous version finish before upgrading, resume by hand any model a killed older build left suspended, then drop the old table.

### Features

* **build:** rename maintained models to dynamic and close their hold gaps ([#1594](https://github.com/sqlstack-io/sqlbuild/issues/1594)) ([1ccf4d9](https://github.com/sqlstack-io/sqlbuild/commit/1ccf4d995ab1dff9a8db3288cf03b89a59f440bc))

## [0.251.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.250.0...v0.251.0) (2026-11-19)


### Features

* maintained models on Snowflake as dynamic tables, paused safely during builds ([#1591](https://github.com/sqlstack-io/sqlbuild/issues/1591)) ([7733deb](https://github.com/sqlstack-io/sqlbuild/commit/7733deb20532a17e4cf402a0a85a83310a70ec72))

## [0.250.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.249.1...v0.250.0) (2026-11-19)


### Features

* acknowledge any attention item, and browse catalog folders as a tree ([#1589](https://github.com/sqlstack-io/sqlbuild/issues/1589)) ([9c0e0e5](https://github.com/sqlstack-io/sqlbuild/commit/9c0e0e5094f482f2252761862a69ac4b04f4eabf))

## [0.249.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.249.0...v0.249.1) (2026-11-18)


### Bug Fixes

* **plan:** read deferred upstreams from the deferred target and trust synced records from their last scan ([#1584](https://github.com/sqlstack-io/sqlbuild/issues/1584)) ([77a12cc](https://github.com/sqlstack-io/sqlbuild/commit/77a12ccc61770bcb965ba83d92e351ffb2bb4ffc))

## [0.249.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.248.0...v0.249.0) (2026-11-18)


### Features

* **plan:** plan from synced state, depend on jobs or tags, and faster plans ([#1580](https://github.com/sqlstack-io/sqlbuild/issues/1580)) ([1fb37f7](https://github.com/sqlstack-io/sqlbuild/commit/1fb37f75ebf1967a11f2d55fef76dac0d6acee0a))

## [0.248.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.247.0...v0.248.0) (2026-11-18)


### Features

* **state:** record each build and seed run in _sqlbuild_runs ([#1579](https://github.com/sqlstack-io/sqlbuild/issues/1579)) ([41cf38f](https://github.com/sqlstack-io/sqlbuild/commit/41cf38fdb10715b7ec399521da86528132681adf))

## [0.247.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.246.0...v0.247.0) (2026-11-18)


### ⚠ BREAKING CHANGES

* **server:** sign in through a trusted reverse proxy ([#1574](https://github.com/sqlstack-io/sqlbuild/issues/1574))

### Features

* **server:** sign in through a trusted reverse proxy ([#1574](https://github.com/sqlstack-io/sqlbuild/issues/1574)) ([7e09416](https://github.com/sqlstack-io/sqlbuild/commit/7e0941649d56738be6d5354f12e73e2fcecbb5be))

## [0.246.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.245.0...v0.246.0) (2026-11-18)


### ⚠ BREAKING CHANGES

* **plan:** list a run's ignored audit failures and finish the paged plan sections ([#1573](https://github.com/sqlstack-io/sqlbuild/issues/1573))

### Features

* **plan:** list a run's ignored audit failures and finish the paged plan sections ([#1573](https://github.com/sqlstack-io/sqlbuild/issues/1573)) ([49cddc7](https://github.com/sqlstack-io/sqlbuild/commit/49cddc7e559787e06abd2f116537251249e1d68b))

## [0.245.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.244.0...v0.245.0) (2026-11-18)


### ⚠ BREAKING CHANGES

* the control store schema changes: runs record ignored audit failures in `sqb_runs.ignored_audit_failures` instead of a reserved node-count key, and stored check results record them in `sqb_warehouse_audit_results.ignored` instead of the result metadata. Job and job group files rename `concurrency_groups` to `pools`, and server.toml launchers rename `concurrency_limits` to `pool_caps`.

### Features

* bring the large-project server work onto main ([#1566](https://github.com/sqlstack-io/sqlbuild/issues/1566)) ([3875c56](https://github.com/sqlstack-io/sqlbuild/commit/3875c56ebdcc73a9a7ae36b8fd146b66fa5d1a73))

## [0.244.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.243.0...v0.244.0) (2026-11-18)


### Features

* **server:** migrate the control store with numbered migrations ([#1563](https://github.com/sqlstack-io/sqlbuild/issues/1563)) ([3f83a7f](https://github.com/sqlstack-io/sqlbuild/commit/3f83a7fa4a1fdec18bb4c4921e4c3146c783c767))

## [0.243.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.242.0...v0.243.0) (2026-11-17)


### Features

* **plan:** say how to fix missing upstreams, and rebuild cloned tables with --changed ([#1562](https://github.com/sqlstack-io/sqlbuild/issues/1562)) ([4c4ffb0](https://github.com/sqlstack-io/sqlbuild/commit/4c4ffb052fd67a7ca2acab4b36c980fd26525791))


### Bug Fixes

* follow the Python fan-in rule for round-trip loads ([#1559](https://github.com/sqlstack-io/sqlbuild/issues/1559)) ([66652f6](https://github.com/sqlstack-io/sqlbuild/commit/66652f6588bf9cbb86a42fb20950f2057d6dd0ef))
* read Python node fingerprints from the preserved loader schema ([#1560](https://github.com/sqlstack-io/sqlbuild/issues/1560)) ([2f0ef09](https://github.com/sqlstack-io/sqlbuild/commit/2f0ef09af68122a51b4421cc232ec7f575323645))

## [0.242.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.241.0...v0.242.0) (2026-11-17)


### ⚠ BREAKING CHANGES

* the dlt and ingestr integrations are removed. A project that declares `dlt_sources` or a source `ingestr` block no longer compiles; declare the source with `managed: true` and load it with a Python `@loader` named after the source. The `dlt` and `ingestr` package extras no longer exist.

### Tests

* add DuckShop cases for warehouse round trips and off-target group members ([#1553](https://github.com/sqlstack-io/sqlbuild/issues/1553)) ([fa63ff6](https://github.com/sqlstack-io/sqlbuild/commit/fa63ff60718d064f2963c3470c979d3c480d879d))

## [0.241.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.240.0...v0.241.0) (2026-11-17)


### ⚠ BREAKING CHANGES

* `sqb compile` fails when a loader depends on a task or asset that reads SQL, unless the project sets `allow_warehouse_round_trips = true` under `[settings]` in sqlbuild_project.toml, and when the SQL graph has a cycle. Plan and build refused both before; compile and `compile --dag` passed them.

### Features

* warehouse round trips, kind: selectors and whole-graph compile refusals ([#1550](https://github.com/sqlstack-io/sqlbuild/issues/1550)) ([78a786a](https://github.com/sqlstack-io/sqlbuild/commit/78a786a5514e13164261ac7e1fc1f311e23ea32c))

## [0.240.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.239.0...v0.240.0) (2026-11-17)


### ⚠ BREAKING CHANGES

* a preserve target with Python loaders, tasks, assets or checks now needs loader_schema, which is where their results are kept. Without it, compile fails with S105, which says to set targets.<name>.loader_schema.

### Bug Fixes

* keep Python node results in one location per target ([#1551](https://github.com/sqlstack-io/sqlbuild/issues/1551)) ([0fc54fa](https://github.com/sqlstack-io/sqlbuild/commit/0fc54faac7f5c8a96c704bd8da58b9ebcfdc3d79))

## [0.239.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.238.2...v0.239.0) (2026-11-17)


### ⚠ BREAKING CHANGES

* the dlt and ingestr integrations are removed. A project that declares `dlt_sources` or a source `ingestr` block no longer compiles; declare the source with `managed: true` and load it with a Python `@loader` named after the source. The `dlt` and `ingestr` package extras no longer exist.

### Features

* remove the dlt and ingestr integrations ([#1554](https://github.com/sqlstack-io/sqlbuild/issues/1554)) ([75d213e](https://github.com/sqlstack-io/sqlbuild/commit/75d213e7d6ba694520467855060bdbf3bb151142))

## [0.238.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.238.1...v0.238.2) (2026-11-17)


### Performance Improvements

* **compile:** stop repeating per-call SQL macro work ([#1549](https://github.com/sqlstack-io/sqlbuild/issues/1549)) ([4740e84](https://github.com/sqlstack-io/sqlbuild/commit/4740e84b4533d1459d03dafa0e820bffd1b4f814))

## [0.238.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.238.0...v0.238.1) (2026-11-17)


### Bug Fixes

* **rules:** report custom rule node findings at model file positions ([#1546](https://github.com/sqlstack-io/sqlbuild/issues/1546)) ([48e4132](https://github.com/sqlstack-io/sqlbuild/commit/48e4132371aa42374dc2b41cf98ee4f6d7519031))

## [0.238.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.237.0...v0.238.0) (2026-11-17)


### Features

* **rules:** give syntax tree nodes names, literal values and source extents ([#1544](https://github.com/sqlstack-io/sqlbuild/issues/1544)) ([b318adc](https://github.com/sqlstack-io/sqlbuild/commit/b318adc07f2e08ced440b64747786348432e6b5a))

## [0.237.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.236.4...v0.237.0) (2026-11-17)


### Features

* report job group cycles at compile and deliver invocation starts first ([#1539](https://github.com/sqlstack-io/sqlbuild/issues/1539)) ([1dce3d9](https://github.com/sqlstack-io/sqlbuild/commit/1dce3d9581bdf832022dd13cdf9a977241e68945))

## [0.236.4](https://github.com/sqlstack-io/sqlbuild/compare/v0.236.3...v0.236.4) (2026-11-17)


### Bug Fixes

* keep the earliest row per source id in state history mirrors ([#1532](https://github.com/sqlstack-io/sqlbuild/issues/1532)) ([4708af5](https://github.com/sqlstack-io/sqlbuild/commit/4708af5069e7cb000c03187bc6207ed072c6ced6))
* stop a single custom-rule host at its next invocation when interrupted ([#1535](https://github.com/sqlstack-io/sqlbuild/issues/1535)) ([fce05cd](https://github.com/sqlstack-io/sqlbuild/commit/fce05cdbab676fc95d6db27d714c551b51c8ffdb))

## [0.236.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.236.2...v0.236.3) (2026-11-17)


### Bug Fixes

* stop on SIGTERM when started with SIGINT ignored, and event-driven interrupt tests ([#1531](https://github.com/sqlstack-io/sqlbuild/issues/1531)) ([f113542](https://github.com/sqlstack-io/sqlbuild/commit/f1135424aa6dfbf47339583cf5bb1bb520bfc8c7))

## [0.236.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.236.1...v0.236.2) (2026-11-17)


### Bug Fixes

* give Python node results and provider setup the selected target ([#1529](https://github.com/sqlstack-io/sqlbuild/issues/1529)) ([c024aea](https://github.com/sqlstack-io/sqlbuild/commit/c024aeaf61731bea5c23032a23f217b49b5bef2c))

## [0.236.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.236.0...v0.236.1) (2026-11-16)


### Bug Fixes

* give the refused FULL backfill of a cursor-intrinsic model its own code S204 ([#1525](https://github.com/sqlstack-io/sqlbuild/issues/1525)) ([f33eb8d](https://github.com/sqlstack-io/sqlbuild/commit/f33eb8deebc8fb3bd7d49ee0fff0ba1fd2213f8f))

## [0.236.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.235.0...v0.236.0) (2026-11-16)


### Features

* target settings for Python nodes and providers, and statement summaries for sqb test ([#1522](https://github.com/sqlstack-io/sqlbuild/issues/1522)) ([28e341a](https://github.com/sqlstack-io/sqlbuild/commit/28e341a94cbc22f647d553ba07a0e7a9f1606896))

## [0.235.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.234.0...v0.235.0) (2026-11-16)


### Features

* replace_key for delete_insert and templates inside quoted config arguments ([#1518](https://github.com/sqlstack-io/sqlbuild/issues/1518)) ([7155c2d](https://github.com/sqlstack-io/sqlbuild/commit/7155c2dd0ee7a2968a1c69e66b4170853c0ad19f))

## [0.234.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.233.1...v0.234.0) (2026-11-16)


### Features

* built-in Snowflake performance rules for JSON copied onto finer rows ([#1515](https://github.com/sqlstack-io/sqlbuild/issues/1515)) ([f450b25](https://github.com/sqlstack-io/sqlbuild/commit/f450b25f5fe323c7a7536a469545cc06dfa1b5ca))

## [0.233.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.233.0...v0.233.1) (2026-11-16)


### Bug Fixes

* stabilise Recall tests, janitor preserve targets and helper-class identity ([#1512](https://github.com/sqlstack-io/sqlbuild/issues/1512)) ([9ca1f7a](https://github.com/sqlstack-io/sqlbuild/commit/9ca1f7a3fb838373a0ace63ea5b26b7a2c19511d))


### Performance Improvements

* keep the build identity out of sqlbuild-rules so edits stop rebuilding it ([#1510](https://github.com/sqlstack-io/sqlbuild/issues/1510)) ([2172ec1](https://github.com/sqlstack-io/sqlbuild/commit/2172ec189430c85a2f773c8c1513f5ec2baec858))

## [0.233.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.232.1...v0.233.0) (2026-11-16)


### Features

* sqb dev terminal screen, one foreground sign-in and bounded warehouse read retries ([#1509](https://github.com/sqlstack-io/sqlbuild/issues/1509)) ([7d35d90](https://github.com/sqlstack-io/sqlbuild/commit/7d35d9020ab1c5c7bb95b0d82b7bfb96cdb4c540))

## [0.232.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.232.0...v0.232.1) (2026-11-15)


### Performance Improvements

* **analysis:** check SQL-macro arguments on the analysis pool and drop duplicate work ([#1506](https://github.com/sqlstack-io/sqlbuild/issues/1506)) ([d94e5b7](https://github.com/sqlstack-io/sqlbuild/commit/d94e5b73efdf72783c7dc2430364c04f96355f78))

## [0.232.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.231.0...v0.232.0) (2026-11-15)


### ⚠ BREAKING CHANGES

* share Python identity work per discovery pass and keep compile phases out of sinks ([#1501](https://github.com/sqlstack-io/sqlbuild/issues/1501))

### Performance Improvements

* share Python identity work per discovery pass and keep compile phases out of sinks ([#1501](https://github.com/sqlstack-io/sqlbuild/issues/1501)) ([d15ee25](https://github.com/sqlstack-io/sqlbuild/commit/d15ee25919dedb6abde6e1b1c6ad8b5a46cf322b))

## [0.231.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.230.1...v0.231.0) (2026-11-15)


### Features

* add SQBRPYTHON rules for orchestration sensors and calendars ([f5bab28](https://github.com/sqlstack-io/sqlbuild/commit/f5bab28d245338a8a474ec13bdf15fcc2d18a280))
* add SQBRPYTHON022 compile-time purity rule ([f5bab28](https://github.com/sqlstack-io/sqlbuild/commit/f5bab28d245338a8a474ec13bdf15fcc2d18a280))
* run commands without provider secrets they don't need ([f5bab28](https://github.com/sqlstack-io/sqlbuild/commit/f5bab28d245338a8a474ec13bdf15fcc2d18a280))
* run project Python tests with sqb test and check them with SQBRPYTHON rules ([f5bab28](https://github.com/sqlstack-io/sqlbuild/commit/f5bab28d245338a8a474ec13bdf15fcc2d18a280))


### Bug Fixes

* keep strings and comments intact when re-indenting expression macro bodies ([#1496](https://github.com/sqlstack-io/sqlbuild/issues/1496)) ([755b468](https://github.com/sqlstack-io/sqlbuild/commit/755b468b24a547e38d622be0bdb3c0f4cff35c4c))

## [0.230.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.230.0...v0.230.1) (2026-11-15)


### Bug Fixes

* lay out Snowflake expression macro bodies instead of dedenting them ([#1494](https://github.com/sqlstack-io/sqlbuild/issues/1494)) ([1e9f04c](https://github.com/sqlstack-io/sqlbuild/commit/1e9f04c5689e3789c1b5551eaa7ed9f76d789127))

## [0.230.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.229.0...v0.230.0) (2026-11-15)


### Features

* add SQBRPYTHON provider layout rules for providers/ ([#1492](https://github.com/sqlstack-io/sqlbuild/issues/1492)) ([43ee21d](https://github.com/sqlstack-io/sqlbuild/commit/43ee21d5b9719e881f09102f2aeb91ce3a1aa705))

## [0.229.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.228.0...v0.229.0) (2026-11-15)


### Features

* add SQBRPYTHON node unit rules for Python nodes under python/ ([#1490](https://github.com/sqlstack-io/sqlbuild/issues/1490)) ([b6e4517](https://github.com/sqlstack-io/sqlbuild/commit/b6e4517aaf3d3d0db54ab17f5073f7fa8fbbfabb))

## [0.228.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.227.0...v0.228.0) (2026-11-15)


### Features

* add opt-in SQBRPYTHON rules for project Python ([#1487](https://github.com/sqlstack-io/sqlbuild/issues/1487)) ([0592ea7](https://github.com/sqlstack-io/sqlbuild/commit/0592ea7e1d2287f73601265839c8f3efd0893b25))

## [0.227.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.226.1...v0.227.0) (2026-11-14)


### Features

* **server:** ad-hoc --vars, --load, --reload and load runs gated by run.vars and run.load ([#1484](https://github.com/sqlstack-io/sqlbuild/issues/1484)) ([b286141](https://github.com/sqlstack-io/sqlbuild/commit/b28614100ab8aa223566ff34db92587cd3db049a))

## [0.226.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.226.0...v0.226.1) (2026-11-14)


### Bug Fixes

* **ui:** cut noise from the overview alerts and the plan page ([#1480](https://github.com/sqlstack-io/sqlbuild/issues/1480)) ([6d34620](https://github.com/sqlstack-io/sqlbuild/commit/6d3462053f41c5dc61d41b092f0453f628ea6d2a))

## [0.226.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.225.0...v0.226.0) (2026-11-14)


### ⚠ BREAKING CHANGES

* order job groups by lineage only, limit Python descriptions, skip checks under --no-audits ([#1476](https://github.com/sqlstack-io/sqlbuild/issues/1476))
* atomic keyed writes, indexed control store and matching loader locations ([#1478](https://github.com/sqlstack-io/sqlbuild/issues/1478))

### Features

* order job groups by lineage only, limit Python descriptions, skip checks under --no-audits ([#1476](https://github.com/sqlstack-io/sqlbuild/issues/1476)) ([4e32d70](https://github.com/sqlstack-io/sqlbuild/commit/4e32d704a58bb75634e3a86dab1295693947131f))


### Bug Fixes

* atomic keyed writes, indexed control store and matching loader locations ([#1478](https://github.com/sqlstack-io/sqlbuild/issues/1478)) ([53d8395](https://github.com/sqlstack-io/sqlbuild/commit/53d8395d1ceb5854c34528541f144b0dde18a5d1))

## [0.225.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.224.0...v0.225.0) (2026-11-14)


### ⚠ BREAKING CHANGES

* turn silent fallbacks into clear errors ([#1473](https://github.com/sqlstack-io/sqlbuild/issues/1473))

### Bug Fixes

* turn silent fallbacks into clear errors ([#1473](https://github.com/sqlstack-io/sqlbuild/issues/1473)) ([b4b19c8](https://github.com/sqlstack-io/sqlbuild/commit/b4b19c849878c2844c005e3e8b61f4464b39f67c))

## [0.224.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.223.0...v0.224.0) (2026-11-14)


### ⚠ BREAKING CHANGES

* **server:** --launchers, --oidc-config and --trusted-proxy-config are replaced by sqb server --config server.toml with [[launchers.docker]], [[launchers.local]], [oidc] and [trusted_proxy] sections. The old flags fail with a pointer to --config.

### Features

* publish Python nodes for jobs, roles and server runs ([#1472](https://github.com/sqlstack-io/sqlbuild/issues/1472)) ([2909eda](https://github.com/sqlstack-io/sqlbuild/commit/2909edafaac51adc6dee780105f018fa60d1f390))
* **server:** configure the server with server.toml and run workers on Podman ([#1470](https://github.com/sqlstack-io/sqlbuild/issues/1470)) ([88cbbd1](https://github.com/sqlstack-io/sqlbuild/commit/88cbbd1cc5339bbb4813855df78e5bc5fb0719b3))


### Bug Fixes

* **worker:** fail a function whose unit test fails, and name it on downstream skips ([#1471](https://github.com/sqlstack-io/sqlbuild/issues/1471)) ([4502c30](https://github.com/sqlstack-io/sqlbuild/commit/4502c306ff68aad46bc882891a4852c7d0f637a5))

## [0.223.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.222.0...v0.223.0) (2026-11-14)


### Features

* **server:** estimated Snowflake query cost per run, node and warehouse ([#1461](https://github.com/sqlstack-io/sqlbuild/issues/1461)) ([16e22dc](https://github.com/sqlstack-io/sqlbuild/commit/16e22dce3ac653bf176257103231b569382f0d78))
* **ui:** build what changed from Overview and Lineage, and show held-back nodes in the plan ([#1464](https://github.com/sqlstack-io/sqlbuild/issues/1464)) ([1ff49a0](https://github.com/sqlstack-io/sqlbuild/commit/1ff49a07f459905c4e68c58ba00479409e833e1c))


### Bug Fixes

* refuse name-based run IDs and fail seeds whose audits fail ([#1469](https://github.com/sqlstack-io/sqlbuild/issues/1469)) ([f83b16c](https://github.com/sqlstack-io/sqlbuild/commit/f83b16c9b858cba856cdcc82c8b82fb45d809554))
* **server:** preview plan --changed from the synced consumption copy ([#1467](https://github.com/sqlstack-io/sqlbuild/issues/1467)) ([d9c6858](https://github.com/sqlstack-io/sqlbuild/commit/d9c6858559420239cdf4ea37498908532b83c119))
* **worker:** record a model blocked by a failing unit test as failed, and name the failed node on downstream skips ([#1466](https://github.com/sqlstack-io/sqlbuild/issues/1466)) ([d17daef](https://github.com/sqlstack-io/sqlbuild/commit/d17daef8af39d0fb10f56124271515a2bd6b301c))

## [0.222.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.221.0...v0.222.0) (2026-11-13)


### Features

* count definition changes and stop --changed at job edges ([#1458](https://github.com/sqlstack-io/sqlbuild/issues/1458)) ([442b9a8](https://github.com/sqlstack-io/sqlbuild/commit/442b9a8735e78ee8bac9d08be38738b7c4f871bf))

## [0.221.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.220.0...v0.221.0) (2026-11-13)


### Features

* **orchestration:** job owner, skip overlap and on_failure retries ([#1453](https://github.com/sqlstack-io/sqlbuild/issues/1453)) ([dba15f4](https://github.com/sqlstack-io/sqlbuild/commit/dba15f456a52b2672987504703945a18d2fcc55a))

## [0.220.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.219.0...v0.220.0) (2026-11-13)


### Features

* **ui:** checks in the catalog, build status by folder, and no owner field ([#1451](https://github.com/sqlstack-io/sqlbuild/issues/1451)) ([a047997](https://github.com/sqlstack-io/sqlbuild/commit/a047997887b1e3eda5dc8d9657b756ef68ceea27))

## [0.219.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.218.0...v0.219.0) (2026-11-13)


### Features

* **ui:** a static click-through DuckShop demo for the website ([#1448](https://github.com/sqlstack-io/sqlbuild/issues/1448)) ([6251280](https://github.com/sqlstack-io/sqlbuild/commit/6251280e9354adc48739a6111bf77949ca824d2e))

## [0.218.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.217.0...v0.218.0) (2026-11-13)


### Features

* **ui:** clearer audit, change and trigger pages, and a signed-in sqb dev UI ([#1445](https://github.com/sqlstack-io/sqlbuild/issues/1445)) ([ec80deb](https://github.com/sqlstack-io/sqlbuild/commit/ec80deb26d4483b96ad5e44fd3483c5f37816b10))

## [0.217.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.216.0...v0.217.0) (2026-11-13)


### Features

* **ui:** plan page in tabs, folder lineage and readable job graphs ([#1442](https://github.com/sqlstack-io/sqlbuild/issues/1442)) ([f242cb2](https://github.com/sqlstack-io/sqlbuild/commit/f242cb280fdb832e316fba7b3df86ef3c5255d49))
* **ui:** show why runs fail and which nodes are stale ([#1440](https://github.com/sqlstack-io/sqlbuild/issues/1440)) ([6730e20](https://github.com/sqlstack-io/sqlbuild/commit/6730e20ffe10059e2a98b609707969231f279257))

## [0.216.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.215.0...v0.216.0) (2026-11-13)


### Features

* **server:** preview plans from the synced warehouse copy ([#1437](https://github.com/sqlstack-io/sqlbuild/issues/1437)) ([45005ee](https://github.com/sqlstack-io/sqlbuild/commit/45005ee38feb4931d3c69a77b81f5ba7dee82dac))

## [0.215.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.214.1...v0.215.0) (2026-11-13)


### Features

* **config:** rename column_contract_mode to check_declared_columns ([#1434](https://github.com/sqlstack-io/sqlbuild/issues/1434)) ([3b7cbe3](https://github.com/sqlstack-io/sqlbuild/commit/3b7cbe30a373970e8a59b39944d5c3a0436b5378))


### Bug Fixes

* **deps:** pin SQLClean 0.9.2 and SQLQuack 0.10.0 ([#1432](https://github.com/sqlstack-io/sqlbuild/issues/1432)) ([8287e67](https://github.com/sqlstack-io/sqlbuild/commit/8287e678d176d28d0ba7abf9d591ccf50fd20c2b))

## [0.214.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.214.0...v0.214.1) (2026-11-12)


### Bug Fixes

* **deps:** pin SQLClean e6ad5fa2 and SQLQuack 0.8.0 ([#1429](https://github.com/sqlstack-io/sqlbuild/issues/1429)) ([dc21de3](https://github.com/sqlstack-io/sqlbuild/commit/dc21de394b1d4be41759d9700bb674296ebe55e8))

## [0.214.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.213.0...v0.214.0) (2026-11-12)


### Features

* return column expression ranges with the node SQL read ([#1426](https://github.com/sqlstack-io/sqlbuild/issues/1426)) ([5e309cc](https://github.com/sqlstack-io/sqlbuild/commit/5e309cc6fd0028fd896dfbea8d2084cd6fd70062))

## [0.213.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.212.0...v0.213.0) (2026-11-12)


### Features

* **format:** lay out clauses, parenthesised groups and windows as SQLClean 0.9.0 does ([226ff14](https://github.com/sqlstack-io/sqlbuild/commit/226ff144aa004a7b8c17a8fc8ff936870dc5afcb))


### Bug Fixes

* **rules:** a custom rule's unqualified `*` projection reports the star's own line and column ([226ff14](https://github.com/sqlstack-io/sqlbuild/commit/226ff144aa004a7b8c17a8fc8ff936870dc5afcb))

## [0.212.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.211.0...v0.212.0) (2026-11-12)


### Features

* **location:** sync a location only after runs end or on request ([#1421](https://github.com/sqlstack-io/sqlbuild/issues/1421)) ([49817f3](https://github.com/sqlstack-io/sqlbuild/commit/49817f3545fa5700bf7fd48d115a36784a85bbd4))
* **location:** sync every state table without waking a suspended warehouse ([#1419](https://github.com/sqlstack-io/sqlbuild/issues/1419)) ([55dd0de](https://github.com/sqlstack-io/sqlbuild/commit/55dd0de9751803450cd1cdb39225276898d2f806))


### Bug Fixes

* keep scheduled builds running through a busy store and planner skips ([#1413](https://github.com/sqlstack-io/sqlbuild/issues/1413)) ([16747e6](https://github.com/sqlstack-io/sqlbuild/commit/16747e6af28928a76635c7b690ca49f124bb8b18))
* **snowflake:** read relation statistics with SHOW OBJECTS ([#1417](https://github.com/sqlstack-io/sqlbuild/issues/1417)) ([1428b5e](https://github.com/sqlstack-io/sqlbuild/commit/1428b5e7cfd2db0fd5209b877a0aee6cf94dfb7c))

## [0.211.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.210.1...v0.211.0) (2026-11-11)


### Features

* **ui:** steadier orchestration pages, reviewed reruns and acknowledgements ([#1409](https://github.com/sqlstack-io/sqlbuild/issues/1409)) ([9e53736](https://github.com/sqlstack-io/sqlbuild/commit/9e537363cdaa626f62893cfd8fc77787336d6c9b))

## [0.210.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.210.0...v0.210.1) (2026-11-11)


### Bug Fixes

* **compile:** `LAG` and `LEAD` with one or two arguments on DuckDB, comma-joined `LATERAL` subqueries that read an earlier FROM item, and lambdas in grouped queries compile again ([c9bf628](https://github.com/sqlstack-io/sqlbuild/commit/c9bf628a942432c474b92d104811db1d0a235a74))
* **compile:** DuckDB JSON casts, `to_json` and `AT TIME ZONE` outputs prove their JSON and TIMESTAMP contract types ([c9bf628](https://github.com/sqlstack-io/sqlbuild/commit/c9bf628a942432c474b92d104811db1d0a235a74))
* **lineage:** a column merged by a set operation takes its strongest branch's transform kind ([c9bf628](https://github.com/sqlstack-io/sqlbuild/commit/c9bf628a942432c474b92d104811db1d0a235a74))

## [0.210.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.209.0...v0.210.0) (2026-11-11)


### Features

* **plan:** `sqb plan --json` now includes each changed model's query diff, config diff and schema findings, as the text plan prints them ([3f335b7](https://github.com/sqlstack-io/sqlbuild/commit/3f335b716783dc5708982316b902493288839157))

## [0.209.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.208.0...v0.209.0) (2026-11-10)


### Features

* **orchestration:** job pages show selectors, targets and declaring file and line ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))
* **orchestration:** sensor pages show the cursor, recent checks and runs started ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))
* **platform:** platform events, server settings, low calendars and connections ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))
* **runs:** rerun selected nodes, cancel matching runs, page past 1,000 ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))
* **runs:** run part of a published job; reruns keep the narrowing ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))
* **selectors:** select jobs and job groups with `job:<name>` or a bare name ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))
* **triggers:** show each trigger's declaration site, targets and next due times ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))
* **ui:** queue, runs timeline and backfill windows ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))
* **ui:** sidebar counts, catalog warehouse objects and microbatch coverage ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))
* **ui:** the plan page shows the location's real sqb plan ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))


### Bug Fixes

* **ui:** tick outcomes show as a coloured dot; relative times no longer shift the layout ([3256a05](https://github.com/sqlstack-io/sqlbuild/commit/3256a056442b9553bb327378cc023646627d4056))

## [0.208.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.207.0...v0.208.0) (2026-11-10)


### Features

* **analysis:** analyse models with SQLQuack's native parsers and semantics ([#1397](https://github.com/sqlstack-io/sqlbuild/issues/1397)) ([c642221](https://github.com/sqlstack-io/sqlbuild/commit/c6422211de5b66bb42b67059873bf781ee41cda2))

## [0.207.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.206.0...v0.207.0) (2026-11-10)


### ⚠ BREAKING CHANGES

* **orchestration:** publication refuses an orchestration declaration whose name matches a model, source or another declaration with D007. Rename the declaration before upgrading.

### Features

* **orchestration:** job, job group, sensor and calendar schedule names join the project's global unique-name check ([cfd29ca](https://github.com/sqlstack-io/sqlbuild/commit/cfd29cad5ba3286b4b4172e0aa9fdff96a8f1b4c))

## [0.206.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.205.1...v0.206.0) (2026-11-09)


### Features

* **triggers:** people who can view a whole target can read a trigger's on/off history: each pause, switch-on, reset and cursor change, with who made it, when and why. Credentials in the reason are redacted ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))
* **ui:** a click stays on the current page until the next page's data is ready, then switches; a slow switch shows a thin bar along the top ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))
* **ui:** clicking nodes in a job's graph selects them (Shift, Ctrl or Cmd adds more), and the selected nodes can be run on their own ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))
* **ui:** every Run button opens a plan page that shows what the command selects and why each node would run; nothing starts until you press Run there ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))
* **ui:** printed output in the run log sits behind a "Show printed output" switch; a failing run's last printed block, which holds its errors, is always shown ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))
* **ui:** the job page puts its schedules, latest run and critical nodes in the header, with Overview, Runs and Code tabs, so the graph fills the page ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))
* **ui:** the run log shows one row per node, with that node's queries folded under it; run-level queries stay in the Statements tab ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))
* **ui:** the trigger page's On/off history shows those changes ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))


### Bug Fixes

* **ui:** a refused reload clears the remembered data, so someone whose access was removed sees the refusal, not old data ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))
* **ui:** pages you return to show their last data at once and refresh it behind the scenes; "Loading…" appears only when a first load is slow ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))
* **ui:** the trigger page shows the reason box only to people who can pause or switch on the trigger ([8d64fb7](https://github.com/sqlstack-io/sqlbuild/commit/8d64fb785b26733b1a756f4e05f50ba0f96cfa98))

## [0.205.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.205.0...v0.205.1) (2026-11-09)


### Performance Improvements

* stop mimalloc asking for transparent huge pages ([#1391](https://github.com/sqlstack-io/sqlbuild/issues/1391)) ([eebb756](https://github.com/sqlstack-io/sqlbuild/commit/eebb75664c654fe4809130f6abc51f27dbcfe087))

## [0.205.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.204.0...v0.205.0) (2026-11-09)


### Features

* **jobs:** the job page shows a job's settings, its group's members in run order, the groups it belongs to and its critical nodes, and can start a full refresh for people with run.rewrite_history ([c0971a2](https://github.com/sqlstack-io/sqlbuild/commit/c0971a2c49b3cdacc1496d9bc8ba3c6bba35b7b9))
* **runs:** the run page shows a failed node's error text and project file, redacted and limited to 2,000 characters, for people with view.evidence on that node. Upgrade the server before its workers: an older server refuses a newer worker's failed-node report ([c0971a2](https://github.com/sqlstack-io/sqlbuild/commit/c0971a2c49b3cdacc1496d9bc8ba3c6bba35b7b9))
* **ui:** backfill a job or group over a cursor window from its launch form ([757a977](https://github.com/sqlstack-io/sqlbuild/commit/757a977a0265a8359f186faa93be4c71f4cf4f0e))
* **ui:** job pages draw their nodes as a lineage graph; a group draws each member job as a box around its nodes, with its last run ([57f4cff](https://github.com/sqlstack-io/sqlbuild/commit/57f4cff5138f34529165450c2eb2649380eb3fed))
* **ui:** location detail and scheduler status from the server's health reads ([757a977](https://github.com/sqlstack-io/sqlbuild/commit/757a977a0265a8359f186faa93be4c71f4cf4f0e))
* **ui:** run header shows the start time, project version and sqb command; a group run's log and statements gather its job runs' ([57f4cff](https://github.com/sqlstack-io/sqlbuild/commit/57f4cff5138f34529165450c2eb2649380eb3fed))
* **ui:** run page shows the first failed node's error inline, orders the timeline by start, and merges events and output into one filterable log. Opening a run with a failed node now records one error.read audit row for people with view.evidence ([57f4cff](https://github.com/sqlstack-io/sqlbuild/commit/57f4cff5138f34529165450c2eb2649380eb3fed))
* **ui:** upcoming schedule times and calendar coverage on the trigger page ([757a977](https://github.com/sqlstack-io/sqlbuild/commit/757a977a0265a8359f186faa93be4c71f4cf4f0e))


### Bug Fixes

* **redaction:** diagnostic and error-text redaction now also covers keys glued to a prefix (such as PGPASSWORD), SQL PASSWORD and IDENTIFIED [WITH plugin] BY values, passwords containing @, and digit passwords in cut connection strings ([c0971a2](https://github.com/sqlstack-io/sqlbuild/commit/c0971a2c49b3cdacc1496d9bc8ba3c6bba35b7b9))
* **runs:** runs record whether they rewrite history (backfills and full refreshes), and the job page no longer shows deferral paths ([c0971a2](https://github.com/sqlstack-io/sqlbuild/commit/c0971a2c49b3cdacc1496d9bc8ba3c6bba35b7b9))
* **server:** the maintenance read returns how many grants were copied to an old-name view, not the GRANT statements ([757a977](https://github.com/sqlstack-io/sqlbuild/commit/757a977a0265a8359f186faa93be4c71f4cf4f0e))
* **server:** the server no longer sends framework error text that names internal types; a plain-text 5xx becomes the generic JSON error ([c0971a2](https://github.com/sqlstack-io/sqlbuild/commit/c0971a2c49b3cdacc1496d9bc8ba3c6bba35b7b9))
* **ui:** a run's origin chip links to its schedule or sensor, or to the run it reruns ([57f4cff](https://github.com/sqlstack-io/sqlbuild/commit/57f4cff5138f34529165450c2eb2649380eb3fed))
* **ui:** group runs list each node once, and a job run's statement SQL loads from its own run ([57f4cff](https://github.com/sqlstack-io/sqlbuild/commit/57f4cff5138f34529165450c2eb2649380eb3fed))
* **ui:** lineage inspector switches nodes without a loading flash, and its header always names the selected node ([57f4cff](https://github.com/sqlstack-io/sqlbuild/commit/57f4cff5138f34529165450c2eb2649380eb3fed))
* **ui:** run statements name their statement kind, and run-level queries read as "run" ([57f4cff](https://github.com/sqlstack-io/sqlbuild/commit/57f4cff5138f34529165450c2eb2649380eb3fed))
* **ui:** top bar popovers such as Run now stay above page graphs ([57f4cff](https://github.com/sqlstack-io/sqlbuild/commit/57f4cff5138f34529165450c2eb2649380eb3fed))
* **worker:** workers stop with a clear message when an older server refuses their report. Upgrade the server before its locations and workers ([c0971a2](https://github.com/sqlstack-io/sqlbuild/commit/c0971a2c49b3cdacc1496d9bc8ba3c6bba35b7b9))

## [0.204.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.203.0...v0.204.0) (2026-11-09)


### Features

* publish column lineage and show it on catalog node pages ([4070f12](https://github.com/sqlstack-io/sqlbuild/commit/4070f12355b3864e8e93de1ab467da2f87fa0798))
* run test, seed, audit and freshness ad-hoc commands on workers ([4070f12](https://github.com/sqlstack-io/sqlbuild/commit/4070f12355b3864e8e93de1ab467da2f87fa0798))
* **ui:** give and remove roles and disable people from the admin pages ([4070f12](https://github.com/sqlstack-io/sqlbuild/commit/4070f12355b3864e8e93de1ab467da2f87fa0798))
* **ui:** show renames, old names and clean-ups on the Maintenance page ([4070f12](https://github.com/sqlstack-io/sqlbuild/commit/4070f12355b3864e8e93de1ab467da2f87fa0798))
* **ui:** show the Overview from live runs, checks, models and deploys ([4070f12](https://github.com/sqlstack-io/sqlbuild/commit/4070f12355b3864e8e93de1ab467da2f87fa0798))
* **ui:** tell a partial viewer why the Overview is empty ([4070f12](https://github.com/sqlstack-io/sqlbuild/commit/4070f12355b3864e8e93de1ab467da2f87fa0798))
* **ui:** test a location's warehouse connection from the Locations page ([4070f12](https://github.com/sqlstack-io/sqlbuild/commit/4070f12355b3864e8e93de1ab467da2f87fa0798))


### Bug Fixes

* run every ad-hoc verb from the worker's verified project ([4070f12](https://github.com/sqlstack-io/sqlbuild/commit/4070f12355b3864e8e93de1ab467da2f87fa0798))
* **ui:** show the approved logos and favicon from the website ([4070f12](https://github.com/sqlstack-io/sqlbuild/commit/4070f12355b3864e8e93de1ab467da2f87fa0798))

## [0.203.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.202.0...v0.203.0) (2026-11-09)


### ⚠ BREAKING CHANGES

* require run.prioritise for job runs and reruns above priority 0

### Features

* **contracts:** prove dynamic pivots from SQLQuack parse trees ([7f41309](https://github.com/sqlstack-io/sqlbuild/commit/7f413098ec481f0d3d73fba5c0ae0384baaeb83f))
* **orchestration:** gzip location snapshot publishes ([7f41309](https://github.com/sqlstack-io/sqlbuild/commit/7f413098ec481f0d3d73fba5c0ae0384baaeb83f))
* parse rule facts, types and syntax trees with SQLQuack ([7f41309](https://github.com/sqlstack-io/sqlbuild/commit/7f413098ec481f0d3d73fba5c0ae0384baaeb83f))
* require run.prioritise for job runs and reruns above priority 0 ([7f41309](https://github.com/sqlstack-io/sqlbuild/commit/7f413098ec481f0d3d73fba5c0ae0384baaeb83f))
* run ad-hoc sqb commands from the web UI ([7f41309](https://github.com/sqlstack-io/sqlbuild/commit/7f413098ec481f0d3d73fba5c0ae0384baaeb83f))
* show run events, statements, SQL and output to people ([7f41309](https://github.com/sqlstack-io/sqlbuild/commit/7f413098ec481f0d3d73fba5c0ae0384baaeb83f))
* **ui:** wire the platform and admin pages to the control API ([7f41309](https://github.com/sqlstack-io/sqlbuild/commit/7f413098ec481f0d3d73fba5c0ae0384baaeb83f))


### Bug Fixes

* render SQL Server functions, schemas, merges and sources the engine accepts, and list warehouse Recall relations portably ([7f41309](https://github.com/sqlstack-io/sqlbuild/commit/7f413098ec481f0d3d73fba5c0ae0384baaeb83f))
* **ui:** stop a burst of control API requests on every live refresh ([7f41309](https://github.com/sqlstack-io/sqlbuild/commit/7f413098ec481f0d3d73fba5c0ae0384baaeb83f))

## [0.202.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.201.0...v0.202.0) (2026-11-08)


### Features

* **ui:** show catalog node detail and finish the lineage pages ([#1377](https://github.com/sqlstack-io/sqlbuild/issues/1377)) ([0624bde](https://github.com/sqlstack-io/sqlbuild/commit/0624bded052898af855378a8f74afac04d60be9f))

## [0.201.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.200.0...v0.201.0) (2026-11-08)


### Features

* **ui:** wire the lineage and changes pages to the live control API ([#1373](https://github.com/sqlstack-io/sqlbuild/issues/1373)) ([20c406a](https://github.com/sqlstack-io/sqlbuild/commit/20c406a4d09bc8d310b9a1537a618f77c12d9594))

## [0.200.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.199.0...v0.200.0) (2026-11-08)


### Features

* **rules:** read custom-rule SQL syntax trees from SQLQuack parsers ([#1358](https://github.com/sqlstack-io/sqlbuild/issues/1358)) ([decd291](https://github.com/sqlstack-io/sqlbuild/commit/decd29162f9a47dd59c3690dd807d111e9937511))

## [0.199.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.198.0...v0.199.0) (2026-11-08)


### Features

* **analysis:** route each dialect's SQL analysis to Polyglot or a native module ([#1354](https://github.com/sqlstack-io/sqlbuild/issues/1354)) ([97ab62c](https://github.com/sqlstack-io/sqlbuild/commit/97ab62c82a511e0fb79ff7f8626f3829a1845b80))


### Bug Fixes

* **ui:** wrap list toolbars instead of clipping their filters and counts ([#1349](https://github.com/sqlstack-io/sqlbuild/issues/1349)) ([702224e](https://github.com/sqlstack-io/sqlbuild/commit/702224e261e03f106e2a028acddedd3486e0939b))

## [0.198.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.197.0...v0.198.0) (2026-11-07)


### ⚠ BREAKING CHANGES

* the first run after upgrading can plan some models as query_changed even though their SQL did not change. On DuckDB, Snowflake and SQLite this affects models that call an unquoted user-defined function, and on SQLite also models calling built-ins such as datetime, date or strftime in lower case; PostgreSQL models are unaffected. Plan that run: affected incremental and microbatch models whose replay_on_change is bounded or full replay or rebuild (even with full_refresh false), sqb build --changed reruns them, and models on the default forward policy only warn.

### Features

* compute query fingerprints from SQLQuack tokens ([#1348](https://github.com/sqlstack-io/sqlbuild/issues/1348)) ([1ee7c8f](https://github.com/sqlstack-io/sqlbuild/commit/1ee7c8f61bbc54fdd97b6b447b6577bba3fbcb6d))

## [0.197.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.196.1...v0.197.0) (2026-11-07)


### Features

* **ui:** list the live catalog from the control API ([#1344](https://github.com/sqlstack-io/sqlbuild/issues/1344)) ([13b233f](https://github.com/sqlstack-io/sqlbuild/commit/13b233f61e35aa1982fc9dac6f53a8841485a00f))


### Bug Fixes

* **adapters:** escape cursor bounds and UDF packages as dialect string literals ([#1346](https://github.com/sqlstack-io/sqlbuild/issues/1346)) ([d3fc0e0](https://github.com/sqlstack-io/sqlbuild/commit/d3fc0e04908434bf758da2abc1ff864a695c1024))

## [0.196.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.196.0...v0.196.1) (2026-11-07)


### Bug Fixes

* **bigquery:** render GoogleSQL column type changes and escapes ([#1341](https://github.com/sqlstack-io/sqlbuild/issues/1341)) ([18f2ac3](https://github.com/sqlstack-io/sqlbuild/commit/18f2ac3ed0edd93b599794640371227c6c324bfd))

## [0.196.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.195.0...v0.196.0) (2026-11-07)


### Features

* **ui:** wire the checks pages to the live control API ([#1338](https://github.com/sqlstack-io/sqlbuild/issues/1338)) ([d7ebacb](https://github.com/sqlstack-io/sqlbuild/commit/d7ebacbccfa6b7ab4b9145471fc88ffecff0042a))

## [0.195.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.194.0...v0.195.0) (2026-11-07)


### Features

* **ui:** wire the jobs and triggers pages to the live control API ([#1336](https://github.com/sqlstack-io/sqlbuild/issues/1336)) ([8b6a91c](https://github.com/sqlstack-io/sqlbuild/commit/8b6a91c474d0d064e2b0d30aaee744df29ef8c55))

## [0.194.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.193.0...v0.194.0) (2026-11-07)


### Features

* **orchestration:** let people read run nodes, triggers and ticks ([#1332](https://github.com/sqlstack-io/sqlbuild/issues/1332)) ([fb13201](https://github.com/sqlstack-io/sqlbuild/commit/fb132010481633df2c8c5776f658380d5f265043))
* **ui:** wire the runs pages to the live control API ([#1334](https://github.com/sqlstack-io/sqlbuild/issues/1334)) ([68a1551](https://github.com/sqlstack-io/sqlbuild/commit/68a1551ce61e1c7010bfac472823e36aadfe1bc2))

## [0.193.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.192.0...v0.193.0) (2026-11-07)


### Features

* **cli:** make sqlbuild a small forwarder to sqb ([#1333](https://github.com/sqlstack-io/sqlbuild/issues/1333)) ([821385d](https://github.com/sqlstack-io/sqlbuild/commit/821385d8af5bbc39ecf23f87f3493bc260882ab6))
* run the orchestration UI shell on the live control API ([#1328](https://github.com/sqlstack-io/sqlbuild/issues/1328)) ([cf07c40](https://github.com/sqlstack-io/sqlbuild/commit/cf07c4016ea4b8595dcc6d2d9e5dcfbb21021403))
* serve the web UI from sqb server and ship it in the wheels ([#1329](https://github.com/sqlstack-io/sqlbuild/issues/1329)) ([1345322](https://github.com/sqlstack-io/sqlbuild/commit/1345322e34957bb1fb7735fc44fc40e7fc86be5d))


### Bug Fixes

* let Recall's final delivery rows use the remaining shutdown budget ([#1325](https://github.com/sqlstack-io/sqlbuild/issues/1325)) ([04e98cb](https://github.com/sqlstack-io/sqlbuild/commit/04e98cbb4b2c3b2ac50024efd8ba025de9cefa71))
* publish audits that share a name as separate snapshot nodes ([#1326](https://github.com/sqlstack-io/sqlbuild/issues/1326)) ([8f0728e](https://github.com/sqlstack-io/sqlbuild/commit/8f0728ec45af3ff9c79cb8761d721e1ee02e6844))
* **security:** name no nodes in authorization denials ([#1322](https://github.com/sqlstack-io/sqlbuild/issues/1322)) ([8d2d2da](https://github.com/sqlstack-io/sqlbuild/commit/8d2d2da23f9b900a233c123fd2b2feae02aa937f))

## [0.192.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.191.0...v0.192.0) (2026-11-06)


### Features

* add microbatch coverage endpoint ([#1319](https://github.com/sqlstack-io/sqlbuild/issues/1319)) ([d9abd83](https://github.com/sqlstack-io/sqlbuild/commit/d9abd8318654bcc3793e52c41f4e97b4e0a9ea73))

## [0.191.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.190.0...v0.191.0) (2026-11-06)


### Features

* add maintenance history endpoint ([#1318](https://github.com/sqlstack-io/sqlbuild/issues/1318)) ([ec9a3b4](https://github.com/sqlstack-io/sqlbuild/commit/ec9a3b4651f97292454779110d301c6e8f8207e7))

## [0.190.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.189.0...v0.190.0) (2026-11-06)


### Features

* read check evidence through the control API ([#1317](https://github.com/sqlstack-io/sqlbuild/issues/1317)) ([bf4a2a2](https://github.com/sqlstack-io/sqlbuild/commit/bf4a2a277e628b634da294855885c7d14784c266))

## [0.189.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.188.0...v0.189.0) (2026-11-06)


### ⚠ BREAKING CHANGES

* control stores created by 0.188.x are not upgraded. The server refuses them with an error saying to recreate the control store; create a new one when upgrading.

### Features

* read checks through the control API ([#1315](https://github.com/sqlstack-io/sqlbuild/issues/1315)) ([865f8f7](https://github.com/sqlstack-io/sqlbuild/commit/865f8f79f5f9e10969420649ed5df41e48eb98f5))

## [0.188.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.187.3...v0.188.0) (2026-11-05)


### Features

* add scheduler backend ([#1282](https://github.com/sqlstack-io/sqlbuild/issues/1282)) ([5f451f8](https://github.com/sqlstack-io/sqlbuild/commit/5f451f88acc929a5e9d7cb101f8ad7c4f65bfdc6))

## [0.187.3](https://github.com/sqlstack-io/sqlbuild/compare/v0.187.2...v0.187.3) (2026-11-02)


### Bug Fixes

* Snowflake time and timestamp precision no longer fails source contracts ([#1294](https://github.com/sqlstack-io/sqlbuild/issues/1294)) ([9c41a61](https://github.com/sqlstack-io/sqlbuild/commit/9c41a61825c3dd5db34f91447143821684bc718c))

## [0.187.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.187.1...v0.187.2) (2026-11-02)


### Performance Improvements

* **rules:** pin SQLClean 0.4.3 for cheaper unused-CTE facts ([#1296](https://github.com/sqlstack-io/sqlbuild/issues/1296)) ([1ba0a3d](https://github.com/sqlstack-io/sqlbuild/commit/1ba0a3df837cdf34c4ef81f9a163127fe62841a9))

## [0.187.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.187.0...v0.187.1) (2026-11-02)


### Bug Fixes

* **duckshop:** declare the columns staging models output and downstream models read ([#1297](https://github.com/sqlstack-io/sqlbuild/issues/1297)) ([43448ef](https://github.com/sqlstack-io/sqlbuild/commit/43448ef00b7150c5c4c60be60a0d1927c2c71ab5))

## [0.187.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.186.2...v0.187.0) (2026-11-02)


### Features

* **rules:** run SQL Rules through the SQLClean engine ([#1283](https://github.com/sqlstack-io/sqlbuild/issues/1283)) ([f7c1e76](https://github.com/sqlstack-io/sqlbuild/commit/f7c1e7662333908bd834eb874df0b313da2cb3e8))

## [0.186.2](https://github.com/sqlstack-io/sqlbuild/compare/v0.186.1...v0.186.2) (2026-10-30)


### Bug Fixes

* retain native planner data through graph traversal ([#1280](https://github.com/sqlstack-io/sqlbuild/issues/1280)) ([90b3a9b](https://github.com/sqlstack-io/sqlbuild/commit/90b3a9b1ca6a895b1f511188448f2114daab472d))

## [0.186.1](https://github.com/sqlstack-io/sqlbuild/compare/v0.186.0...v0.186.1) (2026-10-29)


### Bug Fixes

* match configured snapshot keys and cursors to quoted columns ([#1273](https://github.com/sqlstack-io/sqlbuild/issues/1273)) ([2116208](https://github.com/sqlstack-io/sqlbuild/commit/2116208e354c27cf946c0252f494d0404ab1cf76))

## [0.186.0](https://github.com/sqlstack-io/sqlbuild/compare/v0.185.0...v0.186.0) (2026-10-29)


### Features

* support quoted mixed-case columns and read SQL with adapter lexical rules ([#1270](https://github.com/sqlstack-io/sqlbuild/issues/1270)) ([c3a2295](https://github.com/sqlstack-io/sqlbuild/commit/c3a2295864bb52432093ec9cedb7cfcc775d75fd))

## [0.185.0](https://github.com/chio-labs/sqlbuild/compare/v0.184.1...v0.185.0) (2026-10-28)


### Features

* **benchmarks:** add a DuckShop edge-case stress area ([dd0084a](https://github.com/chio-labs/sqlbuild/commit/dd0084a9554739d0bd3de355d8f6624da2c9457d))

## [0.184.1](https://github.com/chio-labs/sqlbuild/compare/v0.184.0...v0.184.1) (2026-10-28)


### Performance Improvements

* **snowflake:** cut per-model statement overhead, and write a Rules-failed compile to target/compiled-failed ([8d75270](https://github.com/chio-labs/sqlbuild/commit/8d75270ff6582977c958d2334b741c8ea1f757bd))

## [0.184.0](https://github.com/chio-labs/sqlbuild/compare/v0.183.0...v0.184.0) (2026-10-28)


### ⚠ BREAKING CHANGES

* `--format csv` and `--format table` are removed from `sqb query` and `sqb recall query`. Use the default output, `--format long`, or `--json`.

### Features

* harden Recall, unify query output and fix macro slot qualification ([db2f274](https://github.com/chio-labs/sqlbuild/commit/db2f27421a6714828a24e9f2f0a17a93e98c534b))

## [0.183.0](https://github.com/chio-labs/sqlbuild/compare/v0.182.0...v0.183.0) (2026-10-26)


### ⚠ BREAKING CHANGES

* SQLBuild requires DuckDB 2.0. MotherDuck users should stay on 0.182.0 until MotherDuck supports DuckDB 2.0. Database files SQLBuild creates cannot be opened by DuckDB 1.x.

### Features

* move to DuckDB 2.0 ([#1260](https://github.com/chio-labs/sqlbuild/issues/1260)) ([38f885f](https://github.com/chio-labs/sqlbuild/commit/38f885f207b031f8c20a6c4d38646b9f8e890903))

## [0.182.0](https://github.com/chio-labs/sqlbuild/compare/v0.181.0...v0.182.0) (2026-10-26)


### Features

* check enum literals at compile time and fix rule helper and slot checks ([#1258](https://github.com/chio-labs/sqlbuild/issues/1258)) ([229570f](https://github.com/chio-labs/sqlbuild/commit/229570f8afab139927bded0ecd4e9f7a8a2af0f1))

## [0.181.0](https://github.com/chio-labs/sqlbuild/compare/v0.180.0...v0.181.0) (2026-10-26)


### Features

* name failed checks in Dagster failures and make Recall runs self-describing ([#1256](https://github.com/chio-labs/sqlbuild/issues/1256)) ([07fb51a](https://github.com/chio-labs/sqlbuild/commit/07fb51af06fb93255d661d838a20adadb4673cca))

## [0.180.0](https://github.com/chio-labs/sqlbuild/compare/v0.179.0...v0.180.0) (2026-10-26)


### ⚠ BREAKING CHANGES

* **sql-macros:** COLUMN OF SQL macro arguments are removed; use relation slots.

### Features

* **sql-macros:** relation slots with COLUMNS groups, replacing COLUMN OF ([#1254](https://github.com/chio-labs/sqlbuild/issues/1254)) ([911882f](https://github.com/chio-labs/sqlbuild/commit/911882f236dc8979d233f9fc995dfcc0b57f0e39))

## [0.179.0](https://github.com/chio-labs/sqlbuild/compare/v0.178.0...v0.179.0) (2026-10-25)


### ⚠ BREAKING CHANGES

* resolve relative DuckDB and SQLite attach paths from the project directory
* reject Snowflake constructs Snowflake does not support
* on Snowflake, CONNECT_BY_ISLEAF and CONNECT_BY_ISCYCLE now raise E201, and a bare VALUES list as a CTE body, including in SQL-test fixtures, now fails with P001.

### Features

* add a Postgres option to turn off temporary test functions ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))


### Bug Fixes

* compare scenario VARIANT and JSON columns by JSON value in local replay ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* count Python checks in the build completion line, find mocked references on both sides of parenthesised joins, and support sqb mv with Python references ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* keep make skills out of HOME ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* map rule positions back through macro expansion ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* match Snowflake star outputs against lowercase contract columns ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* Polyglot star expansion with EXCLUDE, REPLACE and RENAME, column alias lists, Snowflake typed lambdas and subscript paths, nested set operation grouping, ClickHouse DATE_TRUNC and BigQuery RANGE types ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* register DuckDB UDFs on every test connection and attach each database once ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* reject --json on sqb dbt run and sqb dbt build ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* reject Snowflake constructs Snowflake does not support ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* resolve relative DuckDB and SQLite attach paths from the project directory ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* SQL Server ISO cursor bounds, Databricks schema checks without a catalog, and ClickHouse line comments ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))
* SQLite text timestamp cursors, temporal cast warnings, and dlt and ingestr loading ([b91e2f3](https://github.com/chio-labs/sqlbuild/commit/b91e2f3b615943d7219e970903dae60e1b462823))

## [0.178.0](https://github.com/chio-labs/sqlbuild/compare/v0.177.0...v0.178.0) (2026-10-25)


### ⚠ BREAKING CHANGES

* on Snowflake without QUOTED_IDENTIFIERS_IGNORE_CASE, a quoted lowercase reference such as "bundle_sku" to a listed source column now reports B002 during planning, as Snowflake would reject it against an upper-case column. The listing cannot tell a column really created with a quoted lowercase name apart, so such columns now bind as unquoted names.

### Bug Fixes

* Snowflake, scenario, rule and type correctness batch ([#1250](https://github.com/chio-labs/sqlbuild/issues/1250)) ([d2b4ce2](https://github.com/chio-labs/sqlbuild/commit/d2b4ce287353c24ffbdc6aaf4ed72d17359dffc2))

## [0.177.0](https://github.com/chio-labs/sqlbuild/compare/v0.176.0...v0.177.0) (2026-10-24)


### Features

* **benchmarks:** add the DuckShop 10K generator ([#1248](https://github.com/chio-labs/sqlbuild/issues/1248)) ([3dc8d7f](https://github.com/chio-labs/sqlbuild/commit/3dc8d7f6ac8caac6c601d2ca4f8df548a004f35d))
* type SQL macro calls everywhere, with optional returns, TYPE OF, ANY families and __cte ([#1247](https://github.com/chio-labs/sqlbuild/issues/1247)) ([4e07586](https://github.com/chio-labs/sqlbuild/commit/4e07586c3c0ac31f2f9a65f6a911d6a5870c65d4))

## [0.176.0](https://github.com/chio-labs/sqlbuild/compare/v0.175.0...v0.176.0) (2026-10-24)


### Features

* **benchmarks:** add DuckShop, a dense Snowflake example project ([#1245](https://github.com/chio-labs/sqlbuild/issues/1245)) ([e68476e](https://github.com/chio-labs/sqlbuild/commit/e68476e646c0e56446f03038c77fdd68deca4b3a))

## [0.175.0](https://github.com/chio-labs/sqlbuild/compare/v0.174.0...v0.175.0) (2026-10-24)


### ⚠ BREAKING CHANGES

* fold header descriptions and accept triple-quoted strings ([#1242](https://github.com/chio-labs/sqlbuild/issues/1242))

### Features

* fold header descriptions and accept triple-quoted strings ([#1242](https://github.com/chio-labs/sqlbuild/issues/1242)) ([4fcdd05](https://github.com/chio-labs/sqlbuild/commit/4fcdd05ea05eb2ec8d725e071f7139dd8203ed8e))

## [0.174.0](https://github.com/chio-labs/sqlbuild/compare/v0.173.0...v0.174.0) (2026-10-23)


### Features

* ANY macro arguments, macro return types in contract checks and per-kind macro folder counts ([#1240](https://github.com/chio-labs/sqlbuild/issues/1240)) ([8b9f207](https://github.com/chio-labs/sqlbuild/commit/8b9f2077a8439fb3deb9cf7eb069b2043c023e6a))

## [0.173.0](https://github.com/chio-labs/sqlbuild/compare/v0.172.0...v0.173.0) (2026-10-23)


### Features

* add sqb review to build, test and compare a branch in a temporary schema ([#1238](https://github.com/chio-labs/sqlbuild/issues/1238)) ([6cfb178](https://github.com/chio-labs/sqlbuild/commit/6cfb1782f568de6860b3e2bf2c52caa58163a694))

## [0.172.0](https://github.com/chio-labs/sqlbuild/compare/v0.171.0...v0.172.0) (2026-10-23)


### Features

* show which janitor candidates are in use, and measure and cut custom rule overhead ([#1232](https://github.com/chio-labs/sqlbuild/issues/1232)) ([90970f2](https://github.com/chio-labs/sqlbuild/commit/90970f23c289f4bd5de8d4988bddedd809b2f17e))


### Bug Fixes

* lint SQL macro bodies as compiled and pass SQL macro expansions to Python macros intact ([#1236](https://github.com/chio-labs/sqlbuild/issues/1236)) ([2357ce2](https://github.com/chio-labs/sqlbuild/commit/2357ce2c6550b102cf35bdf3aaa2b1e7944eca8b))

## [0.171.0](https://github.com/chio-labs/sqlbuild/compare/v0.170.0...v0.171.0) (2026-10-23)


### ⚠ BREAKING CHANGES

* Python macros now live in macros/python/ (and the python/ folder of scoped macro roots) and are called as @py.name(...). A macro file directly under a macros/ folder fails with D013, and a bare @name(...) call fails with P014; move files into macros/python/ and replace @name( with @py.name( in project SQL.

### Features

* add typed SQL macros and require [@py](https://github.com/py)./[@sql](https://github.com/sql). macro calls ([#1224](https://github.com/chio-labs/sqlbuild/issues/1224)) ([21a802b](https://github.com/chio-labs/sqlbuild/commit/21a802bfbb22b6cb23eab6be932da2de48beb45f))

## [0.170.0](https://github.com/chio-labs/sqlbuild/compare/v0.169.0...v0.170.0) (2026-10-23)


### Features

* batch renames, Python import rewrites and repairs of existing rule failures in sqb rename and sqb mv ([#1229](https://github.com/chio-labs/sqlbuild/issues/1229)) ([39fef4b](https://github.com/chio-labs/sqlbuild/commit/39fef4b7d80c4e78d987716dd8748918131fae11))

## [0.169.0](https://github.com/chio-labs/sqlbuild/compare/v0.168.0...v0.169.0) (2026-10-23)


### Features

* run only affected tests and scenarios with --since ([#1228](https://github.com/chio-labs/sqlbuild/issues/1228)) ([720539c](https://github.com/chio-labs/sqlbuild/commit/720539c74d2759aec746b4badaebf7783c0a68ac))
* show janitor progress, inspect and archive faster ([#1226](https://github.com/chio-labs/sqlbuild/issues/1226)) ([bc1245c](https://github.com/chio-labs/sqlbuild/commit/bc1245ce7bbdda1ad69a8956d43596267b743abc))

## [0.168.0](https://github.com/chio-labs/sqlbuild/compare/v0.167.2...v0.168.0) (2026-10-22)


### Features

* create the Recall database automatically and lead the Recall docs with the intended workflow ([#1222](https://github.com/chio-labs/sqlbuild/issues/1222)) ([65a5ee0](https://github.com/chio-labs/sqlbuild/commit/65a5ee01e4cb27b197fc4b40b3e0cd7a17dbba66))

## [0.167.2](https://github.com/chio-labs/sqlbuild/compare/v0.167.1...v0.167.2) (2026-10-22)


### Bug Fixes

* let read-only users query Recall on ClickHouse and read each table once ([#1218](https://github.com/chio-labs/sqlbuild/issues/1218)) ([32aa75a](https://github.com/chio-labs/sqlbuild/commit/32aa75a1eb62078ce4c6afc6900a05955cc19a28))

## [0.167.1](https://github.com/chio-labs/sqlbuild/compare/v0.167.0...v0.167.1) (2026-10-22)


### Bug Fixes

* deferral, refactor, microbatch progress, scenario, diff and clone fixes ([#1212](https://github.com/chio-labs/sqlbuild/issues/1212)) ([78b3adc](https://github.com/chio-labs/sqlbuild/commit/78b3adc62b8375ea082bf2ed0d97c5a5fdd7e67f))
* evaluate every rule over the whole project on selected runs ([#1216](https://github.com/chio-labs/sqlbuild/issues/1216)) ([5f46d68](https://github.com/chio-labs/sqlbuild/commit/5f46d68fb9442b3a9c0c007d2ee4aa297f74c792))
* match interrupted connections by the connection, not a reusable id ([#1214](https://github.com/chio-labs/sqlbuild/issues/1214)) ([e1a2850](https://github.com/chio-labs/sqlbuild/commit/e1a285091c1338719dc4da0732a0d98a8dc5cc14))

## [0.167.0](https://github.com/chio-labs/sqlbuild/compare/v0.166.0...v0.167.0) (2026-10-22)


### ⚠ BREAKING CHANGES

* the Recall `connection` key is removed. A configuration that still sets it fails with an error naming `write_connection` and `read_connection`; set both to the old connection to keep the previous behaviour.

### Features

* split Recall read and write connections, faster recall queries, richer failure records ([#1210](https://github.com/chio-labs/sqlbuild/issues/1210)) ([5c70edd](https://github.com/chio-labs/sqlbuild/commit/5c70edd90d6496f3ea8c8a9f96625ba353330578))


### Bug Fixes

* error a unit test when its tested output query fails ([#1208](https://github.com/chio-labs/sqlbuild/issues/1208)) ([e250b75](https://github.com/chio-labs/sqlbuild/commit/e250b755de97d7828ff770bd2304cce6343ffbd7))

## [0.166.0](https://github.com/chio-labs/sqlbuild/compare/v0.165.0...v0.166.0) (2026-10-21)


### Features

* move several models in one sqb mv and match carried declaration layouts ([#1206](https://github.com/chio-labs/sqlbuild/issues/1206)) ([601ccfc](https://github.com/chio-labs/sqlbuild/commit/601ccfc87bb5cb6a64b06dd528aac4a76e28f58a))

## [0.165.0](https://github.com/chio-labs/sqlbuild/compare/v0.164.5...v0.165.0) (2026-10-21)


### ⚠ BREAKING CHANGES

* projects whose audit attachments pass arguments the audit never reads must remove those arguments.

### Bug Fixes

* batch of refactor, sink, audit, CLI and rules fixes ([#1202](https://github.com/chio-labs/sqlbuild/issues/1202)) ([1ecc1d0](https://github.com/chio-labs/sqlbuild/commit/1ecc1d07498943ff8e148e5df0b166ca53b59050))


### Performance Improvements

* **compile:** delta-compile dynamic columns, audit factories and model rules ([#1201](https://github.com/chio-labs/sqlbuild/issues/1201)) ([b5bdb76](https://github.com/chio-labs/sqlbuild/commit/b5bdb7685c2ce268c85387c1ee8cf796eb1f5cc7))

## [0.164.5](https://github.com/chio-labs/sqlbuild/compare/v0.164.4...v0.164.5) (2026-10-21)


### Bug Fixes

* **ingestr:** pin the DuckDB ADBC driver to the installed duckdb version ([#1203](https://github.com/chio-labs/sqlbuild/issues/1203)) ([e1ca0bc](https://github.com/chio-labs/sqlbuild/commit/e1ca0bcce8548969a3cf1f728f054c00e5a659fd))

## [0.164.4](https://github.com/chio-labs/sqlbuild/compare/v0.164.3...v0.164.4) (2026-10-21)


### Bug Fixes

* evaluate project-wide rules over the whole project on selected runs ([#1198](https://github.com/chio-labs/sqlbuild/issues/1198)) ([5556991](https://github.com/chio-labs/sqlbuild/commit/555699187fe21e2579a898b5f9ef80db1e546071))

## [0.164.3](https://github.com/chio-labs/sqlbuild/compare/v0.164.2...v0.164.3) (2026-10-21)


### Performance Improvements

* **format:** remove repeated work from the native SQL formatter ([#1188](https://github.com/chio-labs/sqlbuild/issues/1188)) ([8928936](https://github.com/chio-labs/sqlbuild/commit/8928936359692fca5f59a6b99168cb91c3440dd3))

## [0.164.2](https://github.com/chio-labs/sqlbuild/compare/v0.164.1...v0.164.2) (2026-10-20)


### Performance Improvements

* **format:** format files in parallel and skip unchanged files ([#1183](https://github.com/chio-labs/sqlbuild/issues/1183)) ([1f39065](https://github.com/chio-labs/sqlbuild/commit/1f390652f13d5499f4eee68edb209be605d6a55a))

## [0.164.1](https://github.com/chio-labs/sqlbuild/compare/v0.164.0...v0.164.1) (2026-10-20)


### Bug Fixes

* speed up clone preparation and keep its console output clean ([#1180](https://github.com/chio-labs/sqlbuild/issues/1180)) ([f21d774](https://github.com/chio-labs/sqlbuild/commit/f21d7749138be0b01b705d4ed76170c851933f44))


### Performance Improvements

* build the sqb binary and the extension from one set of compiled dependencies ([#1179](https://github.com/chio-labs/sqlbuild/issues/1179)) ([b4620f4](https://github.com/chio-labs/sqlbuild/commit/b4620f41088363ea5142ee3b40ee2ebfa907fe31))

## [0.164.0](https://github.com/chio-labs/sqlbuild/compare/v0.163.0...v0.164.0) (2026-10-20)


### ⚠ BREAKING CHANGES

* inline `-- sqb: ignore` comments are errors and `[rules] allow_exceptions` is rejected. Move each reviewed deviation into a [[rules.rule_exceptions]] entry and delete the setting.

### Features

* make configuration the only Rule exception mechanism, speed up sqb query and fix exit and cost failures ([#1175](https://github.com/chio-labs/sqlbuild/issues/1175)) ([d8b34c8](https://github.com/chio-labs/sqlbuild/commit/d8b34c89c275b3b056c7d35a84beb5eb94168556))

## [0.163.0](https://github.com/chio-labs/sqlbuild/compare/v0.162.1...v0.163.0) (2026-10-20)


### Features

* answer simple commands in sqb, upgrade fensu and accept SharedMergeTree ([#1170](https://github.com/chio-labs/sqlbuild/issues/1170)) ([bb1c502](https://github.com/chio-labs/sqlbuild/commit/bb1c502837fa4d491f21df665fddedab998d766d))

## [0.162.1](https://github.com/chio-labs/sqlbuild/compare/v0.162.0...v0.162.1) (2026-10-19)


### Bug Fixes

* stop compute log capture deadlocking a command at exit ([#1165](https://github.com/chio-labs/sqlbuild/issues/1165)) ([21727f6](https://github.com/chio-labs/sqlbuild/commit/21727f6320690e04548d08fece08fa22a0e2138b))

## [0.162.0](https://github.com/chio-labs/sqlbuild/compare/v0.161.0...v0.162.0) (2026-10-19)


### Features

* store Recall history in ClickHouse and add replacement sinks ([#1163](https://github.com/chio-labs/sqlbuild/issues/1163)) ([41e183e](https://github.com/chio-labs/sqlbuild/commit/41e183e8203c5685e0ff668e42fadb3e046402af))

## [0.161.0](https://github.com/chio-labs/sqlbuild/compare/v0.160.2...v0.161.0) (2026-10-19)


### Features

* record local command history with Recall ([#1155](https://github.com/chio-labs/sqlbuild/issues/1155)) ([4c0d23f](https://github.com/chio-labs/sqlbuild/commit/4c0d23f89c6c4559c25d303994c7cfd5de6de4a2))


### Bug Fixes

* stop false errors on stars, comments, set operations, snapshots and table-view switches ([#1158](https://github.com/chio-labs/sqlbuild/issues/1158)) ([b21b0ff](https://github.com/chio-labs/sqlbuild/commit/b21b0ff035d97b70415d49b687f63f1be22c2345))

## [0.160.2](https://github.com/chio-labs/sqlbuild/compare/v0.160.1...v0.160.2) (2026-10-19)


### Performance Improvements

* compile only the changed models after an edit ([#1157](https://github.com/chio-labs/sqlbuild/issues/1157)) ([0808c72](https://github.com/chio-labs/sqlbuild/commit/0808c724c9c5c3800071d5c72dd08dbc4d23a9e9))

## [0.160.1](https://github.com/chio-labs/sqlbuild/compare/v0.160.0...v0.160.1) (2026-10-19)


### Bug Fixes

* keep SQLite loader and source timestamps as text and add a waffle shop E2E ([#1154](https://github.com/chio-labs/sqlbuild/issues/1154)) ([f5b655e](https://github.com/chio-labs/sqlbuild/commit/f5b655ee6d95afbea3fa63adefcd47cc04b0e5d7))

## [0.160.0](https://github.com/chio-labs/sqlbuild/compare/v0.159.0...v0.160.0) (2026-10-19)


### Features

* add a ClickHouse adapter and fix CLI rename, errors and test functions ([#1152](https://github.com/chio-labs/sqlbuild/issues/1152)) ([7d3b43a](https://github.com/chio-labs/sqlbuild/commit/7d3b43a760c15aa6a5b4d82e8dbab4e267c59a8c))

## [0.159.0](https://github.com/chio-labs/sqlbuild/compare/v0.158.2...v0.159.0) (2026-10-19)


### Features

* add a SQLite adapter ([#1150](https://github.com/chio-labs/sqlbuild/issues/1150)) ([e86f3a0](https://github.com/chio-labs/sqlbuild/commit/e86f3a00c82a9814b5fc694c00519f97699ac30b))

## [0.158.2](https://github.com/chio-labs/sqlbuild/compare/v0.158.1...v0.158.2) (2026-10-19)


### Bug Fixes

* scenario, SQL test and dialect fixes for fixtures, checks and truth tests ([#1147](https://github.com/chio-labs/sqlbuild/issues/1147)) ([a411860](https://github.com/chio-labs/sqlbuild/commit/a411860fcadf4bd23d509df3f63ba8990ca77029))

## [0.158.1](https://github.com/chio-labs/sqlbuild/compare/v0.158.0...v0.158.1) (2026-10-18)


### Performance Improvements

* cut edit-loop compile overhead in the reuse store, hashing and walks ([#1144](https://github.com/chio-labs/sqlbuild/issues/1144)) ([5f52299](https://github.com/chio-labs/sqlbuild/commit/5f522999845b86a3b9af91a98493d8c1e7de3c3c))

## [0.158.0](https://github.com/chio-labs/sqlbuild/compare/v0.157.4...v0.158.0) (2026-10-18)


### Features

* bound SQL unit test and model execution cost and attach audit metadata ([#1141](https://github.com/chio-labs/sqlbuild/issues/1141)) ([dfdadd8](https://github.com/chio-labs/sqlbuild/commit/dfdadd80df071bde50235150b30eb2bb4124afbe))

## [0.157.4](https://github.com/chio-labs/sqlbuild/compare/v0.157.3...v0.157.4) (2026-10-18)


### Performance Improvements

* read native records directly and shorten the compile tail ([#1139](https://github.com/chio-labs/sqlbuild/issues/1139)) ([98a2133](https://github.com/chio-labs/sqlbuild/commit/98a213385340d0021e1a0dd6c738b3cd765fbc1a))

## [0.157.3](https://github.com/chio-labs/sqlbuild/compare/v0.157.2...v0.157.3) (2026-10-18)


### Performance Improvements

* remove redundant graph-phase scans and parallelise source and resource SQL preparation ([#1137](https://github.com/chio-labs/sqlbuild/issues/1137)) ([4505bbb](https://github.com/chio-labs/sqlbuild/commit/4505bbbba50d5984d8208b3fc2a14bd99f0a52f7))

## [0.157.2](https://github.com/chio-labs/sqlbuild/compare/v0.157.1...v0.157.2) (2026-10-18)


### Performance Improvements

* write the custom-rule host payload natively and decode facts lazily ([#1135](https://github.com/chio-labs/sqlbuild/issues/1135)) ([c7817ab](https://github.com/chio-labs/sqlbuild/commit/c7817ab82a151a6d9e177059feae218e99b7b14a))

## [0.157.1](https://github.com/chio-labs/sqlbuild/compare/v0.157.0...v0.157.1) (2026-10-17)


### Performance Improvements

* cut serial compile work and duplicated parsing on dense projects ([#1130](https://github.com/chio-labs/sqlbuild/issues/1130)) ([409e328](https://github.com/chio-labs/sqlbuild/commit/409e3286f06725fae9bd678c33c566000de4845e))

## [0.157.0](https://github.com/chio-labs/sqlbuild/compare/v0.156.1...v0.157.0) (2026-10-17)


### Code Refactoring

* guard native bindings and read native views, properties and dicts directly ([#1126](https://github.com/chio-labs/sqlbuild/issues/1126)) ([1729fce](https://github.com/chio-labs/sqlbuild/commit/1729fce860671d91a4036eaa87beac035603c0e9))

## [0.156.1](https://github.com/chio-labs/sqlbuild/compare/v0.156.0...v0.156.1) (2026-10-12)


### Performance Improvements

* skip redundant SQL normalisation and CTE scans during compile ([#1088](https://github.com/chio-labs/sqlbuild/issues/1088)) ([3ffcae2](https://github.com/chio-labs/sqlbuild/commit/3ffcae2dbe83a5ec44c62e7b15f9edc9608cdcf6))

## [0.156.0](https://github.com/chio-labs/sqlbuild/compare/v0.155.0...v0.156.0) (2026-10-12)


### Features

* complete native compiler ownership and CLI replay ([#1082](https://github.com/chio-labs/sqlbuild/issues/1082)) ([076d64f](https://github.com/chio-labs/sqlbuild/commit/076d64fd3bfec6ec057bfd3ce573b64eda6ad3a0))


### Bug Fixes

* install companion CLI wheel in release checks ([#1084](https://github.com/chio-labs/sqlbuild/issues/1084)) ([d9d3477](https://github.com/chio-labs/sqlbuild/commit/d9d34774136f0a77bc30965d7e2e68457b538431))
* simplify native TOML config reading and restore error columns ([#1085](https://github.com/chio-labs/sqlbuild/issues/1085)) ([00a533d](https://github.com/chio-labs/sqlbuild/commit/00a533d222c9c6eed0661813bb3619a0068eec45))

## [0.155.0](https://github.com/chio-labs/sqlbuild/compare/v0.154.0...v0.155.0) (2026-10-10)


### Features

* **native:** make native model analysis the default with a native analysis cache ([#1079](https://github.com/chio-labs/sqlbuild/issues/1079)) ([2a73431](https://github.com/chio-labs/sqlbuild/commit/2a7343197e10433f3cafc2e350bc421d9100c3f3))

## [0.154.0](https://github.com/chio-labs/sqlbuild/compare/v0.153.0...v0.154.0) (2026-10-10)


### Features

* **native:** close out M3 shipped-stage ports and delete their Python fallbacks ([#1077](https://github.com/chio-labs/sqlbuild/issues/1077)) ([2cec8a4](https://github.com/chio-labs/sqlbuild/commit/2cec8a423db47698ccf1b96b95b707cd57f75b4c))

## [0.153.0](https://github.com/chio-labs/sqlbuild/compare/v0.152.0...v0.153.0) (2026-10-10)


### Features

* **native:** land the reviewed M4 preview ports and speed fixes together ([#1075](https://github.com/chio-labs/sqlbuild/issues/1075)) ([85a10f0](https://github.com/chio-labs/sqlbuild/commit/85a10f09e67f35d0ab2f4570519ef562368bad10))

## [0.152.0](https://github.com/chio-labs/sqlbuild/compare/v0.151.0...v0.152.0) (2026-10-09)


### Features

* **native:** assemble project resource facts natively behind the preview engine ([#1066](https://github.com/chio-labs/sqlbuild/issues/1066)) ([daf0620](https://github.com/chio-labs/sqlbuild/commit/daf062043373b9b844a681c69d091ee2624f468f))

## [0.151.0](https://github.com/chio-labs/sqlbuild/compare/v0.150.0...v0.151.0) (2026-10-09)


### Features

* **native:** plan SQL tests natively behind the preview engine ([#1056](https://github.com/chio-labs/sqlbuild/issues/1056)) ([509d559](https://github.com/chio-labs/sqlbuild/commit/509d5598d1266021dcfb90dfcfb4c155951c655d))

## [0.150.0](https://github.com/chio-labs/sqlbuild/compare/v0.149.0...v0.150.0) (2026-10-09)


### Features

* **native:** enrich analysis inputs natively behind the preview engine ([#1055](https://github.com/chio-labs/sqlbuild/issues/1055)) ([762eac9](https://github.com/chio-labs/sqlbuild/commit/762eac9e424d436a43b6d2238cbfe0115d9739c1))
* **native:** run metadata checks natively behind the preview engine ([#1058](https://github.com/chio-labs/sqlbuild/issues/1058)) ([9a8e410](https://github.com/chio-labs/sqlbuild/commit/9a8e4109599d9a4a42ab02aba1d412bb3e8db5dc))
* **native:** validate contracts natively behind the preview engine ([#1054](https://github.com/chio-labs/sqlbuild/issues/1054)) ([b930183](https://github.com/chio-labs/sqlbuild/commit/b93018345c9acc4d13000fd86ae5d1963d46bd4c))

## [0.149.0](https://github.com/chio-labs/sqlbuild/compare/v0.148.0...v0.149.0) (2026-10-09)


### Features

* **native:** run semantic checks natively behind the preview engine ([#1050](https://github.com/chio-labs/sqlbuild/issues/1050)) ([62cc5b8](https://github.com/chio-labs/sqlbuild/commit/62cc5b870b023d77aa9d7e07d712df7983329e37))

## [0.148.0](https://github.com/chio-labs/sqlbuild/compare/v0.147.0...v0.148.0) (2026-10-09)


### Features

* **native:** analyse models natively behind the preview engine ([#1045](https://github.com/chio-labs/sqlbuild/issues/1045)) ([4d07a41](https://github.com/chio-labs/sqlbuild/commit/4d07a416da943401f3ef6cfcf6ddb4ecc067c5c3))
* **native:** report macro errors natively without re-running Python ([#1051](https://github.com/chio-labs/sqlbuild/issues/1051)) ([0ce6787](https://github.com/chio-labs/sqlbuild/commit/0ce6787a9eb2a601c0a164cdaf7b4534100ec1ba))
* **scenarios:** reject quoted and materialized scenario CTE names like SQL tests ([#1052](https://github.com/chio-labs/sqlbuild/issues/1052)) ([33fd340](https://github.com/chio-labs/sqlbuild/commit/33fd340bdc416ce459e81e7de036d5aa5154c20f))


### Bug Fixes

* **rename:** suggest the one-step sqb mv command when a rename crosses layers ([#1048](https://github.com/chio-labs/sqlbuild/issues/1048)) ([4f5e8c6](https://github.com/chio-labs/sqlbuild/commit/4f5e8c6a32fd8e74308c3c7114a585dd8b5a88a9))

## [0.147.0](https://github.com/chio-labs/sqlbuild/compare/v0.146.0...v0.147.0) (2026-10-09)


### Features

* **native:** make native rendering the default compiler path ([#1043](https://github.com/chio-labs/sqlbuild/issues/1043)) ([95491e1](https://github.com/chio-labs/sqlbuild/commit/95491e1ed70afe8c834da7841297f7d9663699fc))
* **native:** report SQL test and scenario errors natively ([#1046](https://github.com/chio-labs/sqlbuild/issues/1046)) ([0e87c96](https://github.com/chio-labs/sqlbuild/commit/0e87c96b2e940e025bf2bb771d48ee7f317eadb1))

## [0.146.0](https://github.com/chio-labs/sqlbuild/compare/v0.145.0...v0.146.0) (2026-10-08)


### Features

* **native:** report reference extraction errors natively ([#1037](https://github.com/chio-labs/sqlbuild/issues/1037)) ([8dc2d1e](https://github.com/chio-labs/sqlbuild/commit/8dc2d1e203e3fd3a7cc411d9b4d583435ab911dc))

## [0.145.0](https://github.com/chio-labs/sqlbuild/compare/v0.144.0...v0.145.0) (2026-10-08)


### Features

* **native:** report model config errors natively ([#1042](https://github.com/chio-labs/sqlbuild/issues/1042)) ([19ae79e](https://github.com/chio-labs/sqlbuild/commit/19ae79ebf10aaa96bb381e2a9baa5ea05bb65b8c))

## [0.144.0](https://github.com/chio-labs/sqlbuild/compare/v0.143.1...v0.144.0) (2026-10-08)


### Features

* **native:** build model config and validate models natively behind the preview engine ([#1034](https://github.com/chio-labs/sqlbuild/issues/1034)) ([24e47aa](https://github.com/chio-labs/sqlbuild/commit/24e47aa5399b702a92e2fbc13aac70cf39f8d15a))
* **native:** report attachment errors natively ([#1038](https://github.com/chio-labs/sqlbuild/issues/1038)) ([ee19894](https://github.com/chio-labs/sqlbuild/commit/ee19894bb5328fcb3310e21eff3962934189fb48))
* **native:** report declaration and scope errors natively ([#1033](https://github.com/chio-labs/sqlbuild/issues/1033)) ([241fb56](https://github.com/chio-labs/sqlbuild/commit/241fb56ef8454c7e9c5739cbb3169d4b5e2a0fd1))

## [0.143.1](https://github.com/chio-labs/sqlbuild/compare/v0.143.0...v0.143.1) (2026-10-08)


### Bug Fixes

* **test:** reject mocks reached through reference calls that read referencing helpers ([#1035](https://github.com/chio-labs/sqlbuild/issues/1035)) ([4ba74a0](https://github.com/chio-labs/sqlbuild/commit/4ba74a0ddb72549295f3480537bd229d254107b5))

## [0.143.0](https://github.com/chio-labs/sqlbuild/compare/v0.142.0...v0.143.0) (2026-10-08)


### Features

* **native:** build fast column lineage natively behind the preview engine ([#1029](https://github.com/chio-labs/sqlbuild/issues/1029)) ([e074bd1](https://github.com/chio-labs/sqlbuild/commit/e074bd14e6562132dba7633c3da6485809baa7d9))
* **native:** normalise and compare types natively behind the preview engine ([#1028](https://github.com/chio-labs/sqlbuild/issues/1028)) ([37df06a](https://github.com/chio-labs/sqlbuild/commit/37df06a16390c0b2eba2106d6e521cb765fd1729))

## [0.142.0](https://github.com/chio-labs/sqlbuild/compare/v0.141.0...v0.142.0) (2026-10-08)


### Features

* **native:** extract raw and expanded SQL tests with one native extractor ([#1026](https://github.com/chio-labs/sqlbuild/issues/1026)) ([82b33b0](https://github.com/chio-labs/sqlbuild/commit/82b33b040ff4abb874b56a1fb7fa433610822028))

## [0.141.0](https://github.com/chio-labs/sqlbuild/compare/v0.140.1...v0.141.0) (2026-10-08)


### Features

* **native:** register the analysis stages behind the preview engine ([#1024](https://github.com/chio-labs/sqlbuild/issues/1024)) ([18ed683](https://github.com/chio-labs/sqlbuild/commit/18ed6830b2faa9d41d420d3407530b94132add47))

## [0.140.1](https://github.com/chio-labs/sqlbuild/compare/v0.140.0...v0.140.1) (2026-10-08)


### Bug Fixes

* **test:** resolve mocked and expected-row references consistently in SQL tests ([#1023](https://github.com/chio-labs/sqlbuild/issues/1023)) ([7e908ac](https://github.com/chio-labs/sqlbuild/commit/7e908ac10ffa5f051670b68d1cebc457bca3512a))

## [0.140.0](https://github.com/chio-labs/sqlbuild/compare/v0.139.0...v0.140.0) (2026-10-08)


### Features

* **native:** attach SQL tests, scenarios and functions natively behind the preview engine ([#1022](https://github.com/chio-labs/sqlbuild/issues/1022)) ([4f9a9b7](https://github.com/chio-labs/sqlbuild/commit/4f9a9b7b0d995da796c4f19f846259394a5ddebd))
* **native:** batch and cache macro calls behind the preview engine ([#1013](https://github.com/chio-labs/sqlbuild/issues/1013)) ([8bc5325](https://github.com/chio-labs/sqlbuild/commit/8bc532556ca211de689d8a70c84dc1520058c20e))
* **native:** build compile attachments natively behind the preview engine ([#1018](https://github.com/chio-labs/sqlbuild/issues/1018)) ([79a5b45](https://github.com/chio-labs/sqlbuild/commit/79a5b45407f9f5eadc6e061781be50f0958952b9))
* **native:** extract model references natively behind the preview engine ([#1008](https://github.com/chio-labs/sqlbuild/issues/1008)) ([3fb32ee](https://github.com/chio-labs/sqlbuild/commit/3fb32eec9cdbbe98fbe198bdb421ae8112f4a19c))
* **native:** make native discovery the default compiler engine ([#1003](https://github.com/chio-labs/sqlbuild/issues/1003)) ([d0c6760](https://github.com/chio-labs/sqlbuild/commit/d0c6760b97e286fff945bf41c4ea51dc42dcacaa))
* **native:** parse declaration files natively behind the preview engine ([#1014](https://github.com/chio-labs/sqlbuild/issues/1014)) ([2cb1514](https://github.com/chio-labs/sqlbuild/commit/2cb151480da21249c6a715054eb655a74a729909))
* **native:** resolve declaration contexts and references natively in the preview model loop ([#1012](https://github.com/chio-labs/sqlbuild/issues/1012)) ([b5a2453](https://github.com/chio-labs/sqlbuild/commit/b5a24532295dd05229135aead535db7206e2c873))
* **native:** resolve declaration scopes natively behind a native-preview engine tier ([#1006](https://github.com/chio-labs/sqlbuild/issues/1006)) ([799db35](https://github.com/chio-labs/sqlbuild/commit/799db3580ce36a8b75ba123a0bf603ce7f4ddc52))
* **native:** resolve model configuration natively behind the preview engine ([#1009](https://github.com/chio-labs/sqlbuild/issues/1009)) ([e166844](https://github.com/chio-labs/sqlbuild/commit/e1668441f98c721027118125a00d848926aefeac))


### Bug Fixes

* **compiler:** keep shared-analysis lineage and stage captures deterministic ([#1005](https://github.com/chio-labs/sqlbuild/issues/1005)) ([1175b83](https://github.com/chio-labs/sqlbuild/commit/1175b8367384b11f0ef618dea05aec8e15af12a1))
* **compiler:** reject reference calls that compile cannot replace ([#1011](https://github.com/chio-labs/sqlbuild/issues/1011)) ([57c6da6](https://github.com/chio-labs/sqlbuild/commit/57c6da632edba32d0459e63be0d1facf226cf0f9))
* **compiler:** treat dollar-quoted strings as quoted text in variable substitution ([#1020](https://github.com/chio-labs/sqlbuild/issues/1020)) ([c9b0985](https://github.com/chio-labs/sqlbuild/commit/c9b09854d08ea5b67debe3305dcd9404df7c8f75))
* **native:** report deeply nested header values instead of crashing ([#1015](https://github.com/chio-labs/sqlbuild/issues/1015)) ([eca2cec](https://github.com/chio-labs/sqlbuild/commit/eca2cecc5dc7966d02923cb088b75f5edc36ed02))
* **test:** rewrite references in helper CTEs and order them after their dependencies ([#1019](https://github.com/chio-labs/sqlbuild/issues/1019)) ([620bca0](https://github.com/chio-labs/sqlbuild/commit/620bca02b0a39fd990595d61cba8b23dc8376191))

## [0.139.0](https://github.com/chio-labs/sqlbuild/compare/v0.138.0...v0.139.0) (2026-10-07)


### Features

* make TEST headers, test modes and trailing SELECT 1 optional ([#978](https://github.com/chio-labs/sqlbuild/issues/978)) ([e1e7e62](https://github.com/chio-labs/sqlbuild/commit/e1e7e624819d0d3b3a69b63ace3c9e85e1fceeb4))
* **native:** add core types, exact JSON emitter and config parsing ([#992](https://github.com/chio-labs/sqlbuild/issues/992)) ([6794064](https://github.com/chio-labs/sqlbuild/commit/679406499e67a3abec08d923eed45a2f7604a6cd))
* **native:** discover declarations, SQL tests and YAML files natively ([#999](https://github.com/chio-labs/sqlbuild/issues/999)) ([c0b546f](https://github.com/chio-labs/sqlbuild/commit/c0b546f3dc7ab4cec004da64910f3aede3d6df71))
* **native:** discover models natively behind the compiler engine switch ([#995](https://github.com/chio-labs/sqlbuild/issues/995)) ([d4c7157](https://github.com/chio-labs/sqlbuild/commit/d4c71572807e8b6d006b88f07fd929ea6d720693))


### Bug Fixes

* default targets to the only connection and infer source freshness settings ([#973](https://github.com/chio-labs/sqlbuild/issues/973)) ([a811140](https://github.com/chio-labs/sqlbuild/commit/a811140d5f87a99c475cd3def13768e38d76125e))
* require a TEST() header in SQL test files again ([#1000](https://github.com/chio-labs/sqlbuild/issues/1000)) ([9742975](https://github.com/chio-labs/sqlbuild/commit/97429757124295bc92a0d1ff691ebd6e0a8e28b1))

## [0.138.0](https://github.com/chio-labs/sqlbuild/compare/v0.137.0...v0.138.0) (2026-10-06)


### Features

* **compiler:** add compiler engine switch and differential harness ([#987](https://github.com/chio-labs/sqlbuild/issues/987)) ([94683ca](https://github.com/chio-labs/sqlbuild/commit/94683ca41c1319dff0897988cd0480e49a30bfc2))

## [0.137.0](https://github.com/chio-labs/sqlbuild/compare/v0.136.2...v0.137.0) (2026-10-06)


### Features

* **test:** select unit tests by name and require unique test names ([#989](https://github.com/chio-labs/sqlbuild/issues/989)) ([896c452](https://github.com/chio-labs/sqlbuild/commit/896c4524542d259fd2fac7eb0ea9b5ed80c805af))

## [0.136.2](https://github.com/chio-labs/sqlbuild/compare/v0.136.1...v0.136.2) (2026-10-06)


### Bug Fixes

* **test:** isolate unit-test SQL per model and reserve helper names ([#986](https://github.com/chio-labs/sqlbuild/issues/986)) ([0e38e08](https://github.com/chio-labs/sqlbuild/commit/0e38e087caf64c1f08de14ce18ada37428239487))
* **test:** isolate unit-test SQL per model and reserve helper names ([#986](https://github.com/chio-labs/sqlbuild/issues/986)) ([36b5fc8](https://github.com/chio-labs/sqlbuild/commit/36b5fc83ff1cdfe579431a3e9a1add2fefd6936d))

## [0.136.1](https://github.com/chio-labs/sqlbuild/compare/v0.136.0...v0.136.1) (2026-10-06)


### Bug Fixes

* **scenario:** honour promotion mode and run scenarios concurrently ([#984](https://github.com/chio-labs/sqlbuild/issues/984)) ([b625100](https://github.com/chio-labs/sqlbuild/commit/b62510038de0fa1cce22d300212b7a865bb59cfd))

## [0.136.0](https://github.com/chio-labs/sqlbuild/compare/v0.135.0...v0.136.0) (2026-10-06)


### Features

* shorter CLI forms for selection, global flags, JSON output, scope targets and cursors ([#980](https://github.com/chio-labs/sqlbuild/issues/980)) ([e9a7aa1](https://github.com/chio-labs/sqlbuild/commit/e9a7aa1fea71ddc8f5e94e6001b5fb5c06f6a307))


### Performance Improvements

* **rules:** cut custom-rule host overhead ([#981](https://github.com/chio-labs/sqlbuild/issues/981)) ([7000d36](https://github.com/chio-labs/sqlbuild/commit/7000d364f06b667c8c4a741fd5d252d54b9b9b85))

## [0.135.0](https://github.com/chio-labs/sqlbuild/compare/v0.134.9...v0.135.0) (2026-10-06)


### Features

* default sqb diff to the active target and a size-guarded full comparison ([#976](https://github.com/chio-labs/sqlbuild/issues/976)) ([92cb04e](https://github.com/chio-labs/sqlbuild/commit/92cb04eee890eb6777f354b1e8af2659ff63bd47))

## [0.134.9](https://github.com/chio-labs/sqlbuild/compare/v0.134.8...v0.134.9) (2026-10-06)


### Bug Fixes

* make sqb lineage use the shared project selector parser ([#972](https://github.com/chio-labs/sqlbuild/issues/972)) ([306eceb](https://github.com/chio-labs/sqlbuild/commit/306ecebe853cb0804052cecd6e58539ce506fc50))

## [0.134.8](https://github.com/chio-labs/sqlbuild/compare/v0.134.7...v0.134.8) (2026-10-06)


### Bug Fixes

* **incremental:** reject cursor models with no inputs and allow empty cursor inputs ([#965](https://github.com/chio-labs/sqlbuild/issues/965)) ([a4b86c6](https://github.com/chio-labs/sqlbuild/commit/a4b86c6e17bfa1819739f3a71d92bc07d7c203e8))
* make model: and column: prefixes optional in sqb rename and sqb mv ([#970](https://github.com/chio-labs/sqlbuild/issues/970)) ([0b11ca6](https://github.com/chio-labs/sqlbuild/commit/0b11ca63abadede9b0db4296cf45f3647fd909f3))
* show statement and step progress rows only with --debug ([#967](https://github.com/chio-labs/sqlbuild/issues/967)) ([7e2fdd8](https://github.com/chio-labs/sqlbuild/commit/7e2fdd8f872d394ba8e5896c14e637170b29aea3))
* **snowflake:** create state tables permanent with maximum time travel ([#964](https://github.com/chio-labs/sqlbuild/issues/964)) ([1293e5d](https://github.com/chio-labs/sqlbuild/commit/1293e5df0874b0d02d1dd1e5fb9685fa0795f6de))


### Performance Improvements

* **compile:** reuse discovery, analysis and writes after model-only edits ([#971](https://github.com/chio-labs/sqlbuild/issues/971)) ([372e0c1](https://github.com/chio-labs/sqlbuild/commit/372e0c1da8fefcfb383f8c441cc7cd6e5d8f2399))

## [0.134.7](https://github.com/chio-labs/sqlbuild/compare/v0.134.6...v0.134.7) (2026-10-06)


### Bug Fixes

* no traceback after failed builds, and aligned test statuses ([#962](https://github.com/chio-labs/sqlbuild/issues/962)) ([12ce749](https://github.com/chio-labs/sqlbuild/commit/12ce749bb485c0255f21b4449a21254164605020))
* singular file counts in sqb mv and sqb rename, plain cursor bounds wording in sqb plan ([#961](https://github.com/chio-labs/sqlbuild/issues/961)) ([ea7c27b](https://github.com/chio-labs/sqlbuild/commit/ea7c27b36048130b224938c241483c40cb93ef79))

## [0.134.6](https://github.com/chio-labs/sqlbuild/compare/v0.134.5...v0.134.6) (2026-10-06)


### Performance Improvements

* **compile:** analyze models as soon as their producers finish ([#953](https://github.com/chio-labs/sqlbuild/issues/953)) ([84b50fb](https://github.com/chio-labs/sqlbuild/commit/84b50fb7fa43b0cfb20bcda60ad6b1980f1483f9))
* **compile:** batch analysis preparation normalization ([#957](https://github.com/chio-labs/sqlbuild/issues/957)) ([9a98b2f](https://github.com/chio-labs/sqlbuild/commit/9a98b2f5aa66fdd9e99397c0e83e2f2384776364))
* **compile:** reuse unaffected model renders after model-only edits ([#955](https://github.com/chio-labs/sqlbuild/issues/955)) ([d576523](https://github.com/chio-labs/sqlbuild/commit/d576523acb0620e5b278db1ae70d775d3cdf15ec))

## [0.134.5](https://github.com/chio-labs/sqlbuild/compare/v0.134.4...v0.134.5) (2026-10-05)


### Performance Improvements

* **compile:** reuse the previous compile when no input changed ([#951](https://github.com/chio-labs/sqlbuild/issues/951)) ([0b86fac](https://github.com/chio-labs/sqlbuild/commit/0b86facfcfc28ec4709a095faaad91ed7bf4064a))

## [0.134.4](https://github.com/chio-labs/sqlbuild/compare/v0.134.3...v0.134.4) (2026-10-05)


### Performance Improvements

* **runtime:** chunk captured non-ASCII output on UTF-8 byte boundaries ([#949](https://github.com/chio-labs/sqlbuild/issues/949)) ([e697cd9](https://github.com/chio-labs/sqlbuild/commit/e697cd9ebb7b5fc23e6e87860389ade9c4451edf))

## [0.134.3](https://github.com/chio-labs/sqlbuild/compare/v0.134.2...v0.134.3) (2026-10-05)


### Performance Improvements

* **cli:** load command code only after argument parsing ([#947](https://github.com/chio-labs/sqlbuild/issues/947)) ([8fced25](https://github.com/chio-labs/sqlbuild/commit/8fced258cc141fa475c9af8821f7faa488d2e3d5))

## [0.134.2](https://github.com/chio-labs/sqlbuild/compare/v0.134.1...v0.134.2) (2026-10-04)


### Performance Improvements

* **compile:** keep command models out of the compile import path ([#945](https://github.com/chio-labs/sqlbuild/issues/945)) ([86ab18a](https://github.com/chio-labs/sqlbuild/commit/86ab18ae697e6a781e4f964cf0c81cf56096b1be))
* **rules:** evaluate built-in rules incrementally per model ([#939](https://github.com/chio-labs/sqlbuild/issues/939)) ([6ddd00b](https://github.com/chio-labs/sqlbuild/commit/6ddd00bd2200e20a191895d6796ca0d0afc7a618))

## [0.134.1](https://github.com/chio-labs/sqlbuild/compare/v0.134.0...v0.134.1) (2026-10-04)


### Bug Fixes

* **config:** use the query warehouse for standalone test, scenario and janitor ([#942](https://github.com/chio-labs/sqlbuild/issues/942)) ([311d954](https://github.com/chio-labs/sqlbuild/commit/311d95460ace05463b3f4961192c82e84ee3b13c))

## [0.134.0](https://github.com/chio-labs/sqlbuild/compare/v0.133.6...v0.134.0) (2026-10-04)


### Features

* **config:** select default warehouses per command group ([#941](https://github.com/chio-labs/sqlbuild/issues/941)) ([e0d0706](https://github.com/chio-labs/sqlbuild/commit/e0d0706566bdd1d27ef0038e91435d0441075acc))
* **rules:** repeated JSON parse rule and allow_exceptions setting ([#936](https://github.com/chio-labs/sqlbuild/issues/936)) ([f16a20a](https://github.com/chio-labs/sqlbuild/commit/f16a20af414f74a97f779fb058ca246a0ea0afcf))


### Performance Improvements

* **compile:** lower rules-phase peak memory ([#937](https://github.com/chio-labs/sqlbuild/issues/937)) ([6d35706](https://github.com/chio-labs/sqlbuild/commit/6d35706909caf095517b7cd0de504c7189f94b1a))
* **rules:** check custom-rule module state with one shared snapshot per call ([#940](https://github.com/chio-labs/sqlbuild/issues/940)) ([013e687](https://github.com/chio-labs/sqlbuild/commit/013e687cb6a84f1f592d54d7c7e43ae397de5098))

## [0.133.6](https://github.com/chio-labs/sqlbuild/compare/v0.133.5...v0.133.6) (2026-10-04)


### Performance Improvements

* **compile:** keep native analysis parallel at 10k models ([#934](https://github.com/chio-labs/sqlbuild/issues/934)) ([ad29d02](https://github.com/chio-labs/sqlbuild/commit/ad29d020c748afb98f276dad4911547dfcb7c4ce))

## [0.133.5](https://github.com/chio-labs/sqlbuild/compare/v0.133.4...v0.133.5) (2026-10-04)


### Performance Improvements

* **compile:** read SQL-test relation markers from the parse tree ([#932](https://github.com/chio-labs/sqlbuild/issues/932)) ([d80af81](https://github.com/chio-labs/sqlbuild/commit/d80af8168155f958f133b68a1363c8c0ca8581e6))

## [0.133.4](https://github.com/chio-labs/sqlbuild/compare/v0.133.3...v0.133.4) (2026-10-04)


### Performance Improvements

* **compile:** faster discovery, scope visibility and warm writes ([#930](https://github.com/chio-labs/sqlbuild/issues/930)) ([3a12e4e](https://github.com/chio-labs/sqlbuild/commit/3a12e4e75fc207a210c2fd1d1aacd57587c69e74))

## [0.133.3](https://github.com/chio-labs/sqlbuild/compare/v0.133.2...v0.133.3) (2026-10-04)


### Performance Improvements

* **rules:** run custom rules across host processes ([#928](https://github.com/chio-labs/sqlbuild/issues/928)) ([ee6ea4f](https://github.com/chio-labs/sqlbuild/commit/ee6ea4f26572938e08b1d0b0f366f78fc4fdf3f8))

## [0.133.2](https://github.com/chio-labs/sqlbuild/compare/v0.133.1...v0.133.2) (2026-10-03)


### Performance Improvements

* **compile:** plan SQL tests in the background in every mode ([#926](https://github.com/chio-labs/sqlbuild/issues/926)) ([9f94ebd](https://github.com/chio-labs/sqlbuild/commit/9f94ebdcc1081d3f2534319dc032c7e14560a806))

## [0.133.1](https://github.com/chio-labs/sqlbuild/compare/v0.133.0...v0.133.1) (2026-10-03)


### Bug Fixes

* **compile:** linear missing-description locations and comment-tolerant expected fixtures ([#924](https://github.com/chio-labs/sqlbuild/issues/924)) ([2d8fe1d](https://github.com/chio-labs/sqlbuild/commit/2d8fe1dbc5215e4f26ba701641ac2ccf41fcc2ed))

## [0.133.0](https://github.com/chio-labs/sqlbuild/compare/v0.132.1...v0.133.0) (2026-10-03)


### ⚠ BREAKING CHANGES

* **compile:** projects with undescribed resources no longer compile. SQBRTEST105 was replaced by P010 and must be removed from [rules] select and ignore selectors, which otherwise fail with C000.

### Features

* **compile:** require a description on every named resource ([#917](https://github.com/chio-labs/sqlbuild/issues/917)) ([2fafd63](https://github.com/chio-labs/sqlbuild/commit/2fafd63c7d985b329c059a323a3f16f2629fb7c5))


### Performance Improvements

* **compile:** faster cold compiles ([#922](https://github.com/chio-labs/sqlbuild/issues/922)) ([9311dda](https://github.com/chio-labs/sqlbuild/commit/9311dda90b2a69b190bf23827087e98b84bb52d8))
* **compile:** stop the unused early SQL lint and map lint lines once per file ([#919](https://github.com/chio-labs/sqlbuild/issues/919)) ([9fae2ec](https://github.com/chio-labs/sqlbuild/commit/9fae2ec9c36431f5bf16e7f86cd8a37af894af1b))
* pin polyglot with faster column qualification ([#923](https://github.com/chio-labs/sqlbuild/issues/923)) ([cbe710d](https://github.com/chio-labs/sqlbuild/commit/cbe710d2a6092e3ebe3048c83fed8683355dc16c))

## [0.132.1](https://github.com/chio-labs/sqlbuild/compare/v0.132.0...v0.132.1) (2026-10-02)


### Bug Fixes

* keep set operations after subquery operands at the outer query ([#914](https://github.com/chio-labs/sqlbuild/issues/914)) ([d8d9507](https://github.com/chio-labs/sqlbuild/commit/d8d950779515cd1de3f836bea32bfad736f582da))


### Performance Improvements

* **compile:** reuse rule results on warm and one-edit compiles ([#915](https://github.com/chio-labs/sqlbuild/issues/915)) ([01a2bbd](https://github.com/chio-labs/sqlbuild/commit/01a2bbd7e6dcbc905a776c7111c6eca506bf5368))

## [0.132.0](https://github.com/chio-labs/sqlbuild/compare/v0.131.0...v0.132.0) (2026-10-02)


### ⚠ BREAKING CHANGES

* **compiler:** unknown on_schema_change or replay_on_change values and unknown dlt_sources keys now fail compilation.

### Bug Fixes

* **compiler:** reject unknown schema-change values and follow dialect quoting in compile scanners ([#912](https://github.com/chio-labs/sqlbuild/issues/912)) ([db5cd56](https://github.com/chio-labs/sqlbuild/commit/db5cd56ab3c173c37e860b0a33db6fe468c489ec))

## [0.131.0](https://github.com/chio-labs/sqlbuild/compare/v0.130.1...v0.131.0) (2026-10-02)


### ⚠ BREAKING CHANGES

* **rules:** check audit, test and hook SQL and enforce SQL quality rules ([#910](https://github.com/chio-labs/sqlbuild/issues/910))

### Features

* **rules:** check audit, test and hook SQL and enforce SQL quality rules ([#910](https://github.com/chio-labs/sqlbuild/issues/910)) ([723a25a](https://github.com/chio-labs/sqlbuild/commit/723a25a7fcc8690e9ffb0d8812ea4b31c58e0216))

## [0.130.1](https://github.com/chio-labs/sqlbuild/compare/v0.130.0...v0.130.1) (2026-10-01)


### Bug Fixes

* **planner:** observe source freshness per source and fail plans on missing source tables ([#908](https://github.com/chio-labs/sqlbuild/issues/908)) ([d79e9b7](https://github.com/chio-labs/sqlbuild/commit/d79e9b736e8ad0686309b9b6d50905d050d6b833))

## [0.130.0](https://github.com/chio-labs/sqlbuild/compare/v0.129.1...v0.130.0) (2026-10-01)


### ⚠ BREAKING CHANGES

* **compiler:** unknown keys in MODEL() headers, project defaults, path defaults and sources files now fail compilation.

### Bug Fixes

* **compiler:** reject unknown config keys and keep scenario SQL as authored ([#906](https://github.com/chio-labs/sqlbuild/issues/906)) ([e160823](https://github.com/chio-labs/sqlbuild/commit/e1608238dccefdef0fa9141ed3ae65a7cc6ecb64))

## [0.129.1](https://github.com/chio-labs/sqlbuild/compare/v0.129.0...v0.129.1) (2026-10-01)


### Performance Improvements

* **planner:** read fingerprint state once and keep plan generation linear ([#904](https://github.com/chio-labs/sqlbuild/issues/904)) ([3b5f131](https://github.com/chio-labs/sqlbuild/commit/3b5f131af759c34ff457ea8a6f296f2cd80d0503))

## [0.129.0](https://github.com/chio-labs/sqlbuild/compare/v0.128.0...v0.129.0) (2026-10-01)


### ⚠ BREAKING CHANGES

* **format:** layout-only token formatter with canonical SQL fingerprints ([#902](https://github.com/chio-labs/sqlbuild/issues/902))

### Features

* **format:** layout-only token formatter with canonical SQL fingerprints ([#902](https://github.com/chio-labs/sqlbuild/issues/902)) ([9d81b0f](https://github.com/chio-labs/sqlbuild/commit/9d81b0f55ac80fc31bae6efa3cb4d337a64845fa))

## [0.128.0](https://github.com/chio-labs/sqlbuild/compare/v0.127.2...v0.128.0) (2026-10-01)


### Features

* **cli:** add janitor --target and inspection-only --as preview ([#898](https://github.com/chio-labs/sqlbuild/issues/898)) ([9e7cff5](https://github.com/chio-labs/sqlbuild/commit/9e7cff5a43531b3d36b18f87a67cd908b4122d4c))

## [0.127.2](https://github.com/chio-labs/sqlbuild/compare/v0.127.1...v0.127.2) (2026-10-01)


### Performance Improvements

* **snowflake:** plan from SHOW metadata and run inspection reads concurrently ([#896](https://github.com/chio-labs/sqlbuild/issues/896)) ([f7c8faf](https://github.com/chio-labs/sqlbuild/commit/f7c8fafb451491406b4b328922885f03bbfdde59))

## [0.127.1](https://github.com/chio-labs/sqlbuild/compare/v0.127.0...v0.127.1) (2026-10-01)


### Bug Fixes

* **test:** run model SQL in SQL tests exactly as build sends it ([#893](https://github.com/chio-labs/sqlbuild/issues/893)) ([b6cbd5f](https://github.com/chio-labs/sqlbuild/commit/b6cbd5f537c1d0613b9e6bd40d792b369425bd0e))

## [0.127.0](https://github.com/chio-labs/sqlbuild/compare/v0.126.6...v0.127.0) (2026-09-30)


### Features

* **cli:** add sqb rename and sqb mv refactoring commands ([#891](https://github.com/chio-labs/sqlbuild/issues/891)) ([38029bf](https://github.com/chio-labs/sqlbuild/commit/38029bf6e9cb07453dff0530f338582081325b9d))

## [0.126.6](https://github.com/chio-labs/sqlbuild/compare/v0.126.5...v0.126.6) (2026-09-30)


### Bug Fixes

* **cli:** return native allocator memory within 10 ms by default ([#890](https://github.com/chio-labs/sqlbuild/issues/890)) ([e60652b](https://github.com/chio-labs/sqlbuild/commit/e60652b3b90fab6ff7aba0d172b71a1977d90440))


### Performance Improvements

* **compile:** close the fresh compile gap with ordered native scheduling and mimalloc ([#889](https://github.com/chio-labs/sqlbuild/issues/889)) ([eb9af35](https://github.com/chio-labs/sqlbuild/commit/eb9af359669bd0b7cd9415dea43c86805b5bae65))
* **compile:** reuse per-file facts on warm compiles ([#886](https://github.com/chio-labs/sqlbuild/issues/886)) ([47831f8](https://github.com/chio-labs/sqlbuild/commit/47831f87465d52737ea49a1c22143e3d3ff056f5))

## [0.126.5](https://github.com/chio-labs/sqlbuild/compare/v0.126.4...v0.126.5) (2026-09-29)


### Performance Improvements

* **rules:** reuse compile front-end work in lint and SQL rules ([#884](https://github.com/chio-labs/sqlbuild/issues/884)) ([ba67825](https://github.com/chio-labs/sqlbuild/commit/ba67825db0d2020b9a6e2dc5572d3b6ae613632c))

## [0.126.4](https://github.com/chio-labs/sqlbuild/compare/v0.126.3...v0.126.4) (2026-09-29)


### Performance Improvements

* **compile:** cut cache-write overhead and fresh compile preparation cost ([#882](https://github.com/chio-labs/sqlbuild/issues/882)) ([aea4484](https://github.com/chio-labs/sqlbuild/commit/aea44842d030695e6e2e67977666fc63bc02ccd4))

## [0.126.3](https://github.com/chio-labs/sqlbuild/compare/v0.126.2...v0.126.3) (2026-09-29)


### Bug Fixes

* keep stub-named CTEs from capturing references and the layered benchmark compiling ([#880](https://github.com/chio-labs/sqlbuild/issues/880)) ([5adf6a4](https://github.com/chio-labs/sqlbuild/commit/5adf6a4e202b7a045ceea893de9ec1f88c09fd5d))

## [0.126.2](https://github.com/chio-labs/sqlbuild/compare/v0.126.1...v0.126.2) (2026-09-29)


### Performance Improvements

* **lineage:** analyse traced columns against only referenced relations ([#877](https://github.com/chio-labs/sqlbuild/issues/877)) ([9655a4e](https://github.com/chio-labs/sqlbuild/commit/9655a4e7d7e0f34db423e937cbd4cec4bbed0557))

## [0.126.1](https://github.com/chio-labs/sqlbuild/compare/v0.126.0...v0.126.1) (2026-09-29)


### Performance Improvements

* **plan:** cut plan and build planning time on large projects ([#875](https://github.com/chio-labs/sqlbuild/issues/875)) ([d6be114](https://github.com/chio-labs/sqlbuild/commit/d6be114589f75bc2d907a47938cd20aa157b8d2c))

## [0.126.0](https://github.com/chio-labs/sqlbuild/compare/v0.125.1...v0.126.0) (2026-09-28)


### Features

* **migrations:** keep old model names working with expiring compatibility views ([#871](https://github.com/chio-labs/sqlbuild/issues/871)) ([b67bea0](https://github.com/chio-labs/sqlbuild/commit/b67bea0914cb17772ed2002ca4b6cc14954c5c8f))

## [0.125.1](https://github.com/chio-labs/sqlbuild/compare/v0.125.0...v0.125.1) (2026-09-28)


### Bug Fixes

* **lineage:** expand each shared node once when rendering lineage trees ([#870](https://github.com/chio-labs/sqlbuild/issues/870)) ([78b4626](https://github.com/chio-labs/sqlbuild/commit/78b46264d9bf2e31d7294ef34694c1eb9b25f4ee))

## [0.125.0](https://github.com/chio-labs/sqlbuild/compare/v0.124.2...v0.125.0) (2026-09-28)


### Features

* enforce custom rule hermeticity at runtime ([#868](https://github.com/chio-labs/sqlbuild/issues/868)) ([5fdb062](https://github.com/chio-labs/sqlbuild/commit/5fdb062ab8b94aa5cf9d4b9ab1278e222ebb0381))

## [0.124.2](https://github.com/chio-labs/sqlbuild/compare/v0.124.1...v0.124.2) (2026-09-28)


### Bug Fixes

* run selected Python nodes against upstreams outside the run ([#864](https://github.com/chio-labs/sqlbuild/issues/864)) ([0d1a8b4](https://github.com/chio-labs/sqlbuild/commit/0d1a8b41b96e12a73d50d74397c5edb85b4fb0ae))

## [0.124.1](https://github.com/chio-labs/sqlbuild/compare/v0.124.0...v0.124.1) (2026-09-28)


### Bug Fixes

* small fixes for audits, selection, loads, microbatch cursors, headers and clones ([#862](https://github.com/chio-labs/sqlbuild/issues/862)) ([685e846](https://github.com/chio-labs/sqlbuild/commit/685e846f87822582931f69496512adaaadf12902))

## [0.124.0](https://github.com/chio-labs/sqlbuild/compare/v0.123.0...v0.124.0) (2026-09-28)


### Features

* **migrations:** preserve column data on renames in incremental models ([#860](https://github.com/chio-labs/sqlbuild/issues/860)) ([730d640](https://github.com/chio-labs/sqlbuild/commit/730d6401cc2d6ac952f8251c6700c12dc6bcc86a))

## [0.123.0](https://github.com/chio-labs/sqlbuild/compare/v0.122.0...v0.123.0) (2026-09-28)


### ⚠ BREAKING CHANGES

* macros that emit __ref(), __source() or __seed() in their output now fail compile; pass the reference in as a typed argument.

### Features

* require explicit, typed references in macros, hooks and Python nodes ([#858](https://github.com/chio-labs/sqlbuild/issues/858)) ([3b34bce](https://github.com/chio-labs/sqlbuild/commit/3b34bce3ff6c0e38b865cddd696147f687d5a5e3))

## [0.122.0](https://github.com/chio-labs/sqlbuild/compare/v0.121.0...v0.122.0) (2026-09-27)


### ⚠ BREAKING CHANGES

* audit files outside audits/generic/ and audits/singular/ no longer compile; single-model, source-only, seed-only, and resource-free singular audits fail with P004; top-level audits, schemas, and hooks used only under one folder must move to that folder's _sqlbuild/ roles; unknown seed YAML keys are rejected.

### Features

* scope audits, schemas and hooks, add seed audits and gate targets on attached audits ([#855](https://github.com/chio-labs/sqlbuild/issues/855)) ([8966898](https://github.com/chio-labs/sqlbuild/commit/8966898386ba56e650b734b4df88418f0c2be545))

## [0.121.0](https://github.com/chio-labs/sqlbuild/compare/v0.120.0...v0.121.0) (2026-09-27)


### ⚠ BREAKING CHANGES

* Projects run only in direct mode. Virtual commands, flags, configuration keys, state backends, and prepare_version hooks are removed. Concurrent microbatch event IDs changed; drop existing _sqlbuild_microbatches tables before the next concurrent run. Sequential runs never use this table.

### Features

* remove virtual data environments and validate models at compile time ([#852](https://github.com/chio-labs/sqlbuild/issues/852)) ([0964666](https://github.com/chio-labs/sqlbuild/commit/0964666bbcb66d2b4c55a958bf74633dd08fce59))

## [0.120.0](https://github.com/chio-labs/sqlbuild/compare/v0.119.5...v0.120.0) (2026-09-27)


### ⚠ BREAKING CHANGES

* Python nodes and their helper modules must live under python/ (for example python/tasks/orders.py, imported as python.tasks.orders). Python under tasks/, assets/, checks/, loaders/, factories/, libs/, dagster/, rivers_pipeline/, or a root definitions.py now fails compilation with D016. Python path selectors use python/... instead of tasks/, assets/, checks/, or loaders/.

### Features

* merge Python node folders into python/ ([#850](https://github.com/chio-labs/sqlbuild/issues/850)) ([cbaa787](https://github.com/chio-labs/sqlbuild/commit/cbaa78714a0bd9e8508d8d75d97c998c91c87bfc))

## [0.119.5](https://github.com/chio-labs/sqlbuild/compare/v0.119.4...v0.119.5) (2026-09-27)


### Bug Fixes

* close correctness gaps in Rules, SQL scanners and sqb query ([#848](https://github.com/chio-labs/sqlbuild/issues/848)) ([0fe3fa5](https://github.com/chio-labs/sqlbuild/commit/0fe3fa5cbf209292fafb952f4830ba5fecde4b6a))

## [0.119.4](https://github.com/chio-labs/sqlbuild/compare/v0.119.3...v0.119.4) (2026-09-26)


### Bug Fixes

* keep authored SQL tokens when formatting ([#846](https://github.com/chio-labs/sqlbuild/issues/846)) ([0eb4bb7](https://github.com/chio-labs/sqlbuild/commit/0eb4bb7f0c8759f95d5354936f5e443722f95de1))

## [0.119.3](https://github.com/chio-labs/sqlbuild/compare/v0.119.2...v0.119.3) (2026-09-26)


### Bug Fixes

* qualify Snowflake function discovery by database ([#842](https://github.com/chio-labs/sqlbuild/issues/842)) ([264f84c](https://github.com/chio-labs/sqlbuild/commit/264f84ccabffd68f1b5c66e87cf9db08f375aad4))

## [0.119.2](https://github.com/chio-labs/sqlbuild/compare/v0.119.1...v0.119.2) (2026-09-26)


### Bug Fixes

* colour plan migrations and scope output and stop progress lines merging ([#837](https://github.com/chio-labs/sqlbuild/issues/837)) ([87ac2ef](https://github.com/chio-labs/sqlbuild/commit/87ac2ef1181287c683abdfc74c47f9a75dcaeabd))

## [0.119.1](https://github.com/chio-labs/sqlbuild/compare/v0.119.0...v0.119.1) (2026-09-25)


### Bug Fixes

* preserve empty-fixture lint semantics after Unicode text ([#829](https://github.com/chio-labs/sqlbuild/issues/829)) ([3260499](https://github.com/chio-labs/sqlbuild/commit/3260499bbff2e3d347009419dd9ba4c0cd1f9622))


### Documentation

* add link preview images and show the hero animation on mobile ([#827](https://github.com/chio-labs/sqlbuild/issues/827)) ([0cb0df8](https://github.com/chio-labs/sqlbuild/commit/0cb0df871723eadf8bdc500e8509f345eeb40882))
* add the sqlbuild.com website with the docs at /docs ([#824](https://github.com/chio-labs/sqlbuild/issues/824)) ([68f79f8](https://github.com/chio-labs/sqlbuild/commit/68f79f8f565dc0c5a5278e7591583a6efca5b013))
* centre the link preview cards so square crops stay readable ([#828](https://github.com/chio-labs/sqlbuild/issues/828)) ([71e49ef](https://github.com/chio-labs/sqlbuild/commit/71e49ef90ad2a8c3294aefb9975e85eaaf845a68))

## [0.119.0](https://github.com/chio-labs/sqlbuild/compare/v0.118.3...v0.119.0) (2026-09-25)


### Features

* report unsafe formatting and add join-predicate and final-CTE rules ([#822](https://github.com/chio-labs/sqlbuild/issues/822)) ([cdc6a61](https://github.com/chio-labs/sqlbuild/commit/cdc6a61db862733db305ce43d313e9db72b884a3))

## [0.118.3](https://github.com/chio-labs/sqlbuild/compare/v0.118.2...v0.118.3) (2026-09-25)


### Bug Fixes

* use the current declaration layout in the playground ([#820](https://github.com/chio-labs/sqlbuild/issues/820)) ([6701700](https://github.com/chio-labs/sqlbuild/commit/67017002edcf21c03e97071083105d9ea677d070))

## [0.118.2](https://github.com/chio-labs/sqlbuild/compare/v0.118.1...v0.118.2) (2026-09-25)


### Bug Fixes

* recreate relations missing from the warehouse snapshot ([#818](https://github.com/chio-labs/sqlbuild/issues/818)) ([19b42fd](https://github.com/chio-labs/sqlbuild/commit/19b42fd058392d64692fce77060e59ee2cf2f5cd))

## [0.118.1](https://github.com/chio-labs/sqlbuild/compare/v0.118.0...v0.118.1) (2026-09-25)


### Bug Fixes

* align SQL scanners and remove obsolete implementations ([#815](https://github.com/chio-labs/sqlbuild/issues/815)) ([920a933](https://github.com/chio-labs/sqlbuild/commit/920a933ba7c2c6d4f612320d964e0a57504a61a1))

## [0.118.0](https://github.com/chio-labs/sqlbuild/compare/v0.117.1...v0.118.0) (2026-09-25)


### Features

* **migrations:** keep incremental and snapshot history when models are renamed ([#813](https://github.com/chio-labs/sqlbuild/issues/813)) ([427f4da](https://github.com/chio-labs/sqlbuild/commit/427f4dad2138bf6af49d604315807a7f8b82909a))

## [0.117.1](https://github.com/chio-labs/sqlbuild/compare/v0.117.0...v0.117.1) (2026-09-24)


### Bug Fixes

* consolidate shared behavior and correct snapshot histories ([#811](https://github.com/chio-labs/sqlbuild/issues/811)) ([a1c7168](https://github.com/chio-labs/sqlbuild/commit/a1c7168ded5063ea90062f787cb088bedf8c6b9c))

## [0.117.0](https://github.com/chio-labs/sqlbuild/compare/v0.116.0...v0.117.0) (2026-09-24)


### Features

* **janitor:** archive stale relations before deletion in direct mode ([#809](https://github.com/chio-labs/sqlbuild/issues/809)) ([693e580](https://github.com/chio-labs/sqlbuild/commit/693e58054601db59c0a2e4059a32a37dc354219d))

## [0.116.0](https://github.com/chio-labs/sqlbuild/compare/v0.115.0...v0.116.0) (2026-09-24)


### Features

* **dupscore:** ignore forced adapter overrides and compare call targets ([#807](https://github.com/chio-labs/sqlbuild/issues/807)) ([5f0dbb5](https://github.com/chio-labs/sqlbuild/commit/5f0dbb5599c0d9b8327fb38dcbc3075d6b01cd26))


### Documentation

* add missing 0.113.5 changelog entry for the PIVOT lineage fix ([#805](https://github.com/chio-labs/sqlbuild/issues/805)) ([adb9248](https://github.com/chio-labs/sqlbuild/commit/adb9248105df0137663df40387ca4f73de4b51e3))

## [0.115.0](https://github.com/chio-labs/sqlbuild/compare/v0.114.2...v0.115.0) (2026-09-24)


### Features

* reject empty-input-only SQL tests and fix SQL test helper scope ([#803](https://github.com/chio-labs/sqlbuild/issues/803)) ([b1410f6](https://github.com/chio-labs/sqlbuild/commit/b1410f6aa7cfbf8cc5dc14132e8b912e54194d45))

## [0.114.2](https://github.com/chio-labs/sqlbuild/compare/v0.114.1...v0.114.2) (2026-09-24)


### Bug Fixes

* preserve full-replay history and improve SQL test planning ([#801](https://github.com/chio-labs/sqlbuild/issues/801)) ([d616759](https://github.com/chio-labs/sqlbuild/commit/d616759e95b40d75418f17f3f1614ca29752db12))

## [0.114.1](https://github.com/chio-labs/sqlbuild/compare/v0.114.0...v0.114.1) (2026-09-23)


### Performance Improvements

* focused agent skill and batched Snowflake retention inspection ([#798](https://github.com/chio-labs/sqlbuild/issues/798)) ([2a5a54e](https://github.com/chio-labs/sqlbuild/commit/2a5a54e54179d57cd72886ca2e9a3a1fb0f03542))

## [0.114.0](https://github.com/chio-labs/sqlbuild/compare/v0.113.9...v0.114.0) (2026-09-23)


### Features

* deny time travel retention decreases by default and support per-materialization target retention ([#795](https://github.com/chio-labs/sqlbuild/issues/795)) ([2eea4d9](https://github.com/chio-labs/sqlbuild/commit/2eea4d92d2446d6188599e8e7ae4a79953acdbc7))


### Performance Improvements

* plan SQL tests during warehouse inspection and skip them without tests ([#796](https://github.com/chio-labs/sqlbuild/issues/796)) ([6f1a086](https://github.com/chio-labs/sqlbuild/commit/6f1a0861fbf41c9fd317a21c0d9512532db8dc63))

## [0.113.9](https://github.com/chio-labs/sqlbuild/compare/v0.113.8...v0.113.9) (2026-09-23)


### Bug Fixes

* skip target retention defaults for views ([#793](https://github.com/chio-labs/sqlbuild/issues/793)) ([3d1dd48](https://github.com/chio-labs/sqlbuild/commit/3d1dd48d0388302977dfb994bfa639c42660ab7b))

## [0.113.8](https://github.com/chio-labs/sqlbuild/compare/v0.113.7...v0.113.8) (2026-09-23)


### Bug Fixes

* **format:** make sqb format safe and idempotent ([#791](https://github.com/chio-labs/sqlbuild/issues/791)) ([041a264](https://github.com/chio-labs/sqlbuild/commit/041a2646a2b787084d5f89412b9ade639e90cb88))

## [0.113.7](https://github.com/chio-labs/sqlbuild/compare/v0.113.6...v0.113.7) (2026-09-23)


### Bug Fixes

* faster Snowflake table-type conversion and accurate schema diffs ([#789](https://github.com/chio-labs/sqlbuild/issues/789)) ([a7a7e08](https://github.com/chio-labs/sqlbuild/commit/a7a7e082fa44cc9ba9eeb7905b2939aa35256796))

## [0.113.6](https://github.com/chio-labs/sqlbuild/compare/v0.113.5...v0.113.6) (2026-09-23)


### Performance Improvements

* reuse compiler declaration scope in warm SQL rules ([#787](https://github.com/chio-labs/sqlbuild/issues/787)) ([3304b9d](https://github.com/chio-labs/sqlbuild/commit/3304b9db14be34c7890c748d996ab696ee174ba4))

## [0.113.5](https://github.com/chio-labs/sqlbuild/compare/v0.113.4...v0.113.5) (2026-09-23)


### Bug Fixes

* upgrade Polyglot to 0.12.3 for PIVOT and UNPIVOT star lineage ([#784](https://github.com/chio-labs/sqlbuild/issues/784)) ([f8d4481](https://github.com/chio-labs/sqlbuild/commit/f8d448145002137651609f1b32d602a66287cf06))


### Performance Improvements

* scale declaration scope resolution with many scoped macros ([#782](https://github.com/chio-labs/sqlbuild/issues/782)) ([eb21a7a](https://github.com/chio-labs/sqlbuild/commit/eb21a7a29b553d3ac75ccaeffb9c13a12ea8789f))

## [0.113.4](https://github.com/chio-labs/sqlbuild/compare/v0.113.3...v0.113.4) (2026-09-22)


### Performance Improvements

* speed up warm compiles and upgrade Polyglot to 0.12.2 ([#779](https://github.com/chio-labs/sqlbuild/issues/779)) ([ca25236](https://github.com/chio-labs/sqlbuild/commit/ca25236bb7f8862343c0f38ae0ba8c2277859065))

## [0.113.3](https://github.com/chio-labs/sqlbuild/compare/v0.113.2...v0.113.3) (2026-09-22)


### Performance Improvements

* integrate conservative cold compiler optimizations ([#776](https://github.com/chio-labs/sqlbuild/issues/776)) ([0356503](https://github.com/chio-labs/sqlbuild/commit/0356503996f22c6b2b7e5cb4e3f65e9691d4588b))

## [0.113.2](https://github.com/chio-labs/sqlbuild/compare/v0.113.1...v0.113.2) (2026-09-22)


### Bug Fixes

* **rules:** enforce semantic model layers ([#774](https://github.com/chio-labs/sqlbuild/issues/774)) ([6225ee3](https://github.com/chio-labs/sqlbuild/commit/6225ee36d50129457c6aabebd933820a3494f122))

## [0.113.1](https://github.com/chio-labs/sqlbuild/compare/v0.113.0...v0.113.1) (2026-09-22)


### Performance Improvements

* **compiler:** bound cold analysis and tighten regression budgets ([#772](https://github.com/chio-labs/sqlbuild/issues/772)) ([9f248e6](https://github.com/chio-labs/sqlbuild/commit/9f248e672b52cd7f0abb1647d7c1b68ca1385ff1))

## [0.113.0](https://github.com/chio-labs/sqlbuild/compare/v0.112.2...v0.113.0) (2026-09-21)


### Features

* **observability:** expose microbatch lifecycle bounds ([#770](https://github.com/chio-labs/sqlbuild/issues/770)) ([1470abb](https://github.com/chio-labs/sqlbuild/commit/1470abb46b297184e7fcdf92686a1d75822c8405))

## [0.112.2](https://github.com/chio-labs/sqlbuild/compare/v0.112.1...v0.112.2) (2026-09-21)


### Performance Improvements

* accelerate no-cache cold compiles ([#768](https://github.com/chio-labs/sqlbuild/issues/768)) ([794b9dd](https://github.com/chio-labs/sqlbuild/commit/794b9dd1d973a3fc86db45a8eea76696aa21a3ab))

## [0.112.1](https://github.com/chio-labs/sqlbuild/compare/v0.112.0...v0.112.1) (2026-09-21)


### Performance Improvements

* accelerate warm incremental compiles ([#766](https://github.com/chio-labs/sqlbuild/issues/766)) ([82e353d](https://github.com/chio-labs/sqlbuild/commit/82e353d4fc539faf5d9f9f6f3688621ef58633ee))

## [0.112.0](https://github.com/chio-labs/sqlbuild/compare/v0.111.1...v0.112.0) (2026-09-21)


### Features

* **format:** accelerate selected test formatting ([#764](https://github.com/chio-labs/sqlbuild/issues/764)) ([1782e00](https://github.com/chio-labs/sqlbuild/commit/1782e00ce21d4b12850f66fb266b4534dd5765e2))

## [0.111.1](https://github.com/chio-labs/sqlbuild/compare/v0.111.0...v0.111.1) (2026-09-21)


### Performance Improvements

* **compiler:** reduce compile memory and latency ([#758](https://github.com/chio-labs/sqlbuild/issues/758)) ([359ef00](https://github.com/chio-labs/sqlbuild/commit/359ef002d6ec295785e4a19f48f90e5f14058151))


### Documentation

* clarify auto-merge ownership ([#762](https://github.com/chio-labs/sqlbuild/issues/762)) ([1891652](https://github.com/chio-labs/sqlbuild/commit/1891652e80e9ecbc64c74d9a5bf1daffcb2cfee7))

## [0.111.0](https://github.com/chio-labs/sqlbuild/compare/v0.110.7...v0.111.0) (2026-09-21)


### Features

* improve Dagster checks and test fixtures ([#759](https://github.com/chio-labs/sqlbuild/issues/759)) ([a5923fa](https://github.com/chio-labs/sqlbuild/commit/a5923fa7948ae53802e762f1895dbb77ab48e60f))

## [0.110.7](https://github.com/chio-labs/sqlbuild/compare/v0.110.6...v0.110.7) (2026-09-20)


### Bug Fixes

* batch clone fingerprint finalization ([#756](https://github.com/chio-labs/sqlbuild/issues/756)) ([20eab8f](https://github.com/chio-labs/sqlbuild/commit/20eab8f16c78f49a55187e0904c1732c844eee13))

## [0.110.6](https://github.com/chio-labs/sqlbuild/compare/v0.110.5...v0.110.6) (2026-09-20)


### Bug Fixes

* type null-only SQL test fixtures ([#754](https://github.com/chio-labs/sqlbuild/issues/754)) ([7ca2da3](https://github.com/chio-labs/sqlbuild/commit/7ca2da372e9d04fdcffab6a574705c6a3834aa2e))

## [0.110.5](https://github.com/chio-labs/sqlbuild/compare/v0.110.4...v0.110.5) (2026-09-20)


### Bug Fixes

* align configured rules with selected analysis ([#752](https://github.com/chio-labs/sqlbuild/issues/752)) ([956e993](https://github.com/chio-labs/sqlbuild/commit/956e993bfbd4189174ce32af0fbd7e4d74718fc6))

## [0.110.4](https://github.com/chio-labs/sqlbuild/compare/v0.110.3...v0.110.4) (2026-09-20)


### Bug Fixes

* **planner:** avoid duplicate planning work ([#750](https://github.com/chio-labs/sqlbuild/issues/750)) ([0219c74](https://github.com/chio-labs/sqlbuild/commit/0219c744bdf89bc63bd4a7f879a8dc2a2ce403c0))

## [0.110.3](https://github.com/chio-labs/sqlbuild/compare/v0.110.2...v0.110.3) (2026-09-20)


### Bug Fixes

* reduce large-project planning work ([#748](https://github.com/chio-labs/sqlbuild/issues/748)) ([c553f54](https://github.com/chio-labs/sqlbuild/commit/c553f54f36f71f076043191998cbebe391719acd))

## [0.110.2](https://github.com/chio-labs/sqlbuild/compare/v0.110.1...v0.110.2) (2026-09-19)


### Performance Improvements

* reduce semantic compile analysis cost ([#746](https://github.com/chio-labs/sqlbuild/issues/746)) ([107ab8f](https://github.com/chio-labs/sqlbuild/commit/107ab8fadefff7b68d76c2892f37692ec7e859cf))

## [0.110.1](https://github.com/chio-labs/sqlbuild/compare/v0.110.0...v0.110.1) (2026-09-19)


### Bug Fixes

* harden SQL analysis for complex projects ([#744](https://github.com/chio-labs/sqlbuild/issues/744)) ([b373c93](https://github.com/chio-labs/sqlbuild/commit/b373c938fa39f0a164ae423accd0d618b1dd7025))

## [0.110.0](https://github.com/chio-labs/sqlbuild/compare/v0.109.0...v0.110.0) (2026-09-18)


### Features

* add target execution limits ([#742](https://github.com/chio-labs/sqlbuild/issues/742)) ([02f0e18](https://github.com/chio-labs/sqlbuild/commit/02f0e181390e127891cb495227a00d1f69bb9fc8))

## [0.109.0](https://github.com/chio-labs/sqlbuild/compare/v0.108.1...v0.109.0) (2026-09-18)


### Features

* support table function fixtures in model tests ([#740](https://github.com/chio-labs/sqlbuild/issues/740)) ([d09b53a](https://github.com/chio-labs/sqlbuild/commit/d09b53a110f423b88d034559cd791516b06d59f0))

## [0.108.1](https://github.com/chio-labs/sqlbuild/compare/v0.108.0...v0.108.1) (2026-09-18)


### Bug Fixes

* distinguish Snowflake START WITH from CTEs ([#738](https://github.com/chio-labs/sqlbuild/issues/738)) ([b39bd91](https://github.com/chio-labs/sqlbuild/commit/b39bd916d2189dc85e8817c0892d31893472ef3a))

## [0.108.0](https://github.com/chio-labs/sqlbuild/compare/v0.107.0...v0.108.0) (2026-09-18)


### Features

* govern dynamic pivot column families ([#736](https://github.com/chio-labs/sqlbuild/issues/736)) ([0cdcb45](https://github.com/chio-labs/sqlbuild/commit/0cdcb456b8348f8ff32b6d921ab9ceae7a52a564))

## [0.107.0](https://github.com/chio-labs/sqlbuild/compare/v0.106.1...v0.107.0) (2026-09-18)


### Features

* polish raw query diff output ([#734](https://github.com/chio-labs/sqlbuild/issues/734)) ([04fc86f](https://github.com/chio-labs/sqlbuild/commit/04fc86fb4df760cbe18990362e15d4aa48b74242))

## [0.106.1](https://github.com/chio-labs/sqlbuild/compare/v0.106.0...v0.106.1) (2026-09-18)


### Bug Fixes

* evaluate authored numeric decisions structurally ([#732](https://github.com/chio-labs/sqlbuild/issues/732)) ([6753680](https://github.com/chio-labs/sqlbuild/commit/675368088271854ef5087012cba4742f99e530c8))

## [0.106.0](https://github.com/chio-labs/sqlbuild/compare/v0.105.0...v0.106.0) (2026-09-18)


### Features

* configure authoritative contract name types ([#730](https://github.com/chio-labs/sqlbuild/issues/730)) ([6887bbc](https://github.com/chio-labs/sqlbuild/commit/6887bbc940196bc84619b6e273141904f2ba9069))

## [0.105.0](https://github.com/chio-labs/sqlbuild/compare/v0.104.1...v0.105.0) (2026-09-18)


### Features

* add raw query diff inputs ([#728](https://github.com/chio-labs/sqlbuild/issues/728)) ([af7308c](https://github.com/chio-labs/sqlbuild/commit/af7308cd5e4dbb030209ed16ca6fa9ab0b85fc68))

## [0.104.1](https://github.com/chio-labs/sqlbuild/compare/v0.104.0...v0.104.1) (2026-09-18)


### Bug Fixes

* accept proven dependency wildcards ([#726](https://github.com/chio-labs/sqlbuild/issues/726)) ([cb5f01e](https://github.com/chio-labs/sqlbuild/commit/cb5f01e727edac5ccb1c69efb9a80dfbb783a178))

## [0.104.0](https://github.com/chio-labs/sqlbuild/compare/v0.103.7...v0.104.0) (2026-09-18)


### Features

* apply contract defaults to sources ([#724](https://github.com/chio-labs/sqlbuild/issues/724)) ([5ad3e97](https://github.com/chio-labs/sqlbuild/commit/5ad3e9736aadf401ec47033a5af71a723ffc4d73))

## [0.103.7](https://github.com/chio-labs/sqlbuild/compare/v0.103.6...v0.103.7) (2026-09-18)


### Bug Fixes

* inspect contracts through active connection ([#722](https://github.com/chio-labs/sqlbuild/issues/722)) ([b7a1260](https://github.com/chio-labs/sqlbuild/commit/b7a1260fd7e613224e441ce38111c49d9a846706))

## [0.103.6](https://github.com/chio-labs/sqlbuild/compare/v0.103.5...v0.103.6) (2026-09-18)


### Bug Fixes

* normalize contract adoption paths ([#720](https://github.com/chio-labs/sqlbuild/issues/720)) ([2c4e160](https://github.com/chio-labs/sqlbuild/commit/2c4e160d0a97154ad2fee15b106db9cb56537c6f))

## [0.103.5](https://github.com/chio-labs/sqlbuild/compare/v0.103.4...v0.103.5) (2026-09-18)


### Bug Fixes

* separate audit checks from schema nullability ([#718](https://github.com/chio-labs/sqlbuild/issues/718)) ([5616d37](https://github.com/chio-labs/sqlbuild/commit/5616d375adbb6de841bbb306ae1d3bb731979609))

## [0.103.4](https://github.com/chio-labs/sqlbuild/compare/v0.103.3...v0.103.4) (2026-09-18)


### Bug Fixes

* resolve Snowflake output aliases ([#716](https://github.com/chio-labs/sqlbuild/issues/716)) ([df68807](https://github.com/chio-labs/sqlbuild/commit/df688074a4cd11dcaedad76eb65e89d12d73a3bc))
* resolve Snowflake values columns ([#714](https://github.com/chio-labs/sqlbuild/issues/714)) ([02a3f98](https://github.com/chio-labs/sqlbuild/commit/02a3f9895e42def50d719a46cec9ca2e10b184a8))

## [0.103.3](https://github.com/chio-labs/sqlbuild/compare/v0.103.2...v0.103.3) (2026-09-18)


### Bug Fixes

* infer SQL predicate output types ([#713](https://github.com/chio-labs/sqlbuild/issues/713)) ([072b7f1](https://github.com/chio-labs/sqlbuild/commit/072b7f1e868c6ac43d1fcfa6325bf17e951ce1d4))

## [0.103.2](https://github.com/chio-labs/sqlbuild/compare/v0.103.1...v0.103.2) (2026-09-17)


### Bug Fixes

* refine nullability after SQL filters ([#711](https://github.com/chio-labs/sqlbuild/issues/711)) ([55c5a90](https://github.com/chio-labs/sqlbuild/commit/55c5a9042be479deecb07cf487d9de3021ea2362))

## [0.103.1](https://github.com/chio-labs/sqlbuild/compare/v0.103.0...v0.103.1) (2026-09-17)


### Bug Fixes

* use upstream Polyglot parser ([#709](https://github.com/chio-labs/sqlbuild/issues/709)) ([5fc1178](https://github.com/chio-labs/sqlbuild/commit/5fc11781a78f5a2396dc3fa74d7776da39448465))

## [0.103.0](https://github.com/chio-labs/sqlbuild/compare/v0.102.5...v0.103.0) (2026-09-17)


### Features

* require types on enforced contract columns ([#707](https://github.com/chio-labs/sqlbuild/issues/707)) ([1a0b340](https://github.com/chio-labs/sqlbuild/commit/1a0b34040451d3e027d0ed662937ea725352c397))

## [0.102.5](https://github.com/chio-labs/sqlbuild/compare/v0.102.4...v0.102.5) (2026-09-17)


### Bug Fixes

* ignore cast type parameters in literal rules ([#705](https://github.com/chio-labs/sqlbuild/issues/705)) ([2d2b8d5](https://github.com/chio-labs/sqlbuild/commit/2d2b8d5784f5fd14e3c70531f2484bfe66321367))

## [0.102.4](https://github.com/chio-labs/sqlbuild/compare/v0.102.3...v0.102.4) (2026-09-17)


### Bug Fixes

* map final CTE contract outputs by name ([#703](https://github.com/chio-labs/sqlbuild/issues/703)) ([83a3f53](https://github.com/chio-labs/sqlbuild/commit/83a3f5359ce1882c7d7ec459f8e0052e32a7e350))

## [0.102.3](https://github.com/chio-labs/sqlbuild/compare/v0.102.2...v0.102.3) (2026-09-17)


### Bug Fixes

* preserve cast type spellings in formatter ([#701](https://github.com/chio-labs/sqlbuild/issues/701)) ([5b0d301](https://github.com/chio-labs/sqlbuild/commit/5b0d301562c7545f216a9f6a1eee8f3238d54cd6))

## [0.102.2](https://github.com/chio-labs/sqlbuild/compare/v0.102.1...v0.102.2) (2026-09-17)


### Bug Fixes

* trust exact contract output casts ([#699](https://github.com/chio-labs/sqlbuild/issues/699)) ([3483ab3](https://github.com/chio-labs/sqlbuild/commit/3483ab38f07bf10acb98fc0d7fa873f0d83fb6f9))

## [0.102.1](https://github.com/chio-labs/sqlbuild/compare/v0.102.0...v0.102.1) (2026-09-17)


### Bug Fixes

* resolve fixture columns through CTEs ([#697](https://github.com/chio-labs/sqlbuild/issues/697)) ([09feed9](https://github.com/chio-labs/sqlbuild/commit/09feed94ff48b5b75b5c9acd5a3cd8e3af173936))

## [0.102.0](https://github.com/chio-labs/sqlbuild/compare/v0.101.16...v0.102.0) (2026-09-17)


### Features

* enforce explicit contract output types ([#695](https://github.com/chio-labs/sqlbuild/issues/695)) ([50f0fa3](https://github.com/chio-labs/sqlbuild/commit/50f0fa3709a96fb73cba208e09eb6ff015560dbd))

## [0.101.16](https://github.com/chio-labs/sqlbuild/compare/v0.101.15...v0.101.16) (2026-09-17)


### Bug Fixes

* preserve inferred types through CTEs ([#693](https://github.com/chio-labs/sqlbuild/issues/693)) ([222be68](https://github.com/chio-labs/sqlbuild/commit/222be68b0c75ee5585b74c71f7a9db67d428bb46))

## [0.101.15](https://github.com/chio-labs/sqlbuild/compare/v0.101.14...v0.101.15) (2026-09-17)


### Bug Fixes

* distinguish model column audit checks ([#691](https://github.com/chio-labs/sqlbuild/issues/691)) ([3b174d4](https://github.com/chio-labs/sqlbuild/commit/3b174d45389e587362fc7d1f881d209353a45b70))

## [0.101.14](https://github.com/chio-labs/sqlbuild/compare/v0.101.13...v0.101.14) (2026-09-16)


### Bug Fixes

* validate open relation fixtures ([#689](https://github.com/chio-labs/sqlbuild/issues/689)) ([a9563ac](https://github.com/chio-labs/sqlbuild/commit/a9563ac47e501ca062a5fbf3e2eaa29eae97e812))

## [0.101.13](https://github.com/chio-labs/sqlbuild/compare/v0.101.12...v0.101.13) (2026-09-16)


### Bug Fixes

* identify authored numeric literals ([#687](https://github.com/chio-labs/sqlbuild/issues/687)) ([237343f](https://github.com/chio-labs/sqlbuild/commit/237343f255b7a39c9133c4033bb70771b5657cf1))

## [0.101.12](https://github.com/chio-labs/sqlbuild/compare/v0.101.11...v0.101.12) (2026-09-16)


### Bug Fixes

* clarify project layer remediation ([#685](https://github.com/chio-labs/sqlbuild/issues/685)) ([1ee489c](https://github.com/chio-labs/sqlbuild/commit/1ee489cc962a48b4a48b444613f30f1b856dcd3b))

## [0.101.11](https://github.com/chio-labs/sqlbuild/compare/v0.101.10...v0.101.11) (2026-09-16)


### Bug Fixes

* allow irreducible output shapes ([#683](https://github.com/chio-labs/sqlbuild/issues/683)) ([172012a](https://github.com/chio-labs/sqlbuild/commit/172012a9703d70e4293a2ad409a177ef92f87161))

## [0.101.10](https://github.com/chio-labs/sqlbuild/compare/v0.101.9...v0.101.10) (2026-09-16)


### Bug Fixes

* preserve Snowflake cursor timestamp semantics ([#681](https://github.com/chio-labs/sqlbuild/issues/681)) ([8f9680a](https://github.com/chio-labs/sqlbuild/commit/8f9680ad622cefb7897b1a9c8ecdef4c5e6fc015))

## [0.101.9](https://github.com/chio-labs/sqlbuild/compare/v0.101.8...v0.101.9) (2026-09-16)


### Bug Fixes

* recover CTE types for typed models ([#679](https://github.com/chio-labs/sqlbuild/issues/679)) ([0d7aac1](https://github.com/chio-labs/sqlbuild/commit/0d7aac1b6ae1fd503eb9892e17534fbdfd3578f7))

## [0.101.8](https://github.com/chio-labs/sqlbuild/compare/v0.101.7...v0.101.8) (2026-09-16)


### Bug Fixes

* allow stars over dynamic pivots ([#677](https://github.com/chio-labs/sqlbuild/issues/677)) ([045d088](https://github.com/chio-labs/sqlbuild/commit/045d088cf9f223febcc7d7eccdae039cd370bf0a))

## [0.101.7](https://github.com/chio-labs/sqlbuild/compare/v0.101.6...v0.101.7) (2026-09-16)


### Bug Fixes

* preserve varchar cast lengths in inference ([#675](https://github.com/chio-labs/sqlbuild/issues/675)) ([a4bbf02](https://github.com/chio-labs/sqlbuild/commit/a4bbf0298d7b765258ef606d0f0ae7065eff9355))

## [0.101.6](https://github.com/chio-labs/sqlbuild/compare/v0.101.5...v0.101.6) (2026-09-16)


### Bug Fixes

* preserve explicit null ordering during format ([#673](https://github.com/chio-labs/sqlbuild/issues/673)) ([2c5d692](https://github.com/chio-labs/sqlbuild/commit/2c5d692827e61993150f9bd3b8f66b89826c86ca))

## [0.101.5](https://github.com/chio-labs/sqlbuild/compare/v0.101.4...v0.101.5) (2026-09-16)


### Bug Fixes

* ignore commented dependency calls in model rules ([#671](https://github.com/chio-labs/sqlbuild/issues/671)) ([2bfea0f](https://github.com/chio-labs/sqlbuild/commit/2bfea0f1acc809939fc6042742b0233303cfecf6))

## [0.101.4](https://github.com/chio-labs/sqlbuild/compare/v0.101.3...v0.101.4) (2026-09-16)


### Bug Fixes

* accept keyword-named terminal columns ([#669](https://github.com/chio-labs/sqlbuild/issues/669)) ([827d19c](https://github.com/chio-labs/sqlbuild/commit/827d19c0e2186950ddbbf1ebc5cfa343e101c525))

## [0.101.3](https://github.com/chio-labs/sqlbuild/compare/v0.101.2...v0.101.3) (2026-09-15)


### Bug Fixes

* preserve cast types through final CTEs ([#667](https://github.com/chio-labs/sqlbuild/issues/667)) ([0e45708](https://github.com/chio-labs/sqlbuild/commit/0e4570876306c20b1bf0edf7700c172b35095e07))

## [0.101.2](https://github.com/chio-labs/sqlbuild/compare/v0.101.1...v0.101.2) (2026-09-15)


### Bug Fixes

* accept spaced timezone cursor suffixes ([#664](https://github.com/chio-labs/sqlbuild/issues/664)) ([21d3ab4](https://github.com/chio-labs/sqlbuild/commit/21d3ab47c9b8178a86fddfdd8335fe6eb0ea27a1))

## [0.101.1](https://github.com/chio-labs/sqlbuild/compare/v0.101.0...v0.101.1) (2026-09-14)


### Bug Fixes

* ignore derived relations in scalar queries ([#662](https://github.com/chio-labs/sqlbuild/issues/662)) ([45ae3a4](https://github.com/chio-labs/sqlbuild/commit/45ae3a4920440c087fc35b458fa3a6b489ec00b8))

## [0.101.0](https://github.com/chio-labs/sqlbuild/compare/v0.100.8...v0.101.0) (2026-09-14)


### Features

* require named query relations ([#660](https://github.com/chio-labs/sqlbuild/issues/660)) ([327a4fa](https://github.com/chio-labs/sqlbuild/commit/327a4fa8df234a24ab68de6aa2378c2aa4ab77b4))

## [0.100.8](https://github.com/chio-labs/sqlbuild/compare/v0.100.7...v0.100.8) (2026-09-14)


### Bug Fixes

* allow stars in dependency imports ([#658](https://github.com/chio-labs/sqlbuild/issues/658)) ([924ba63](https://github.com/chio-labs/sqlbuild/commit/924ba63efaaddbb78b85a491f8dcb45d240eeaa8))

## [0.100.7](https://github.com/chio-labs/sqlbuild/compare/v0.100.6...v0.100.7) (2026-09-14)


### Bug Fixes

* respect SQL resource semantics ([#656](https://github.com/chio-labs/sqlbuild/issues/656)) ([4f7e327](https://github.com/chio-labs/sqlbuild/commit/4f7e3274c37e0ba0e131e1841f163a6346680481))

## [0.100.6](https://github.com/chio-labs/sqlbuild/compare/v0.100.5...v0.100.6) (2026-09-14)


### Bug Fixes

* allow ceremonial final CTE reads ([#654](https://github.com/chio-labs/sqlbuild/issues/654)) ([d620a74](https://github.com/chio-labs/sqlbuild/commit/d620a74bc960c8e4ebb0e0417a29272b45015e18))

## [0.100.5](https://github.com/chio-labs/sqlbuild/compare/v0.100.4...v0.100.5) (2026-09-13)


### Bug Fixes

* infer commented projection names ([#652](https://github.com/chio-labs/sqlbuild/issues/652)) ([08f04df](https://github.com/chio-labs/sqlbuild/commit/08f04dfc82190763363a0ec05a03db03eb3a2175))

## [0.100.4](https://github.com/chio-labs/sqlbuild/compare/v0.100.3...v0.100.4) (2026-09-13)


### Bug Fixes

* preserve framework CTE references ([#650](https://github.com/chio-labs/sqlbuild/issues/650)) ([37b8ed1](https://github.com/chio-labs/sqlbuild/commit/37b8ed100c9f0cc055dd629978b9578d1b56f061))

## [0.100.3](https://github.com/chio-labs/sqlbuild/compare/v0.100.2...v0.100.3) (2026-09-13)


### Bug Fixes

* isolate nested SQL rule contexts ([#648](https://github.com/chio-labs/sqlbuild/issues/648)) ([dad03f4](https://github.com/chio-labs/sqlbuild/commit/dad03f47c796012b4573d0cc2aedd23f58d0748f))

## [0.100.2](https://github.com/chio-labs/sqlbuild/compare/v0.100.1...v0.100.2) (2026-09-13)


### Bug Fixes

* preserve description escapes ([#646](https://github.com/chio-labs/sqlbuild/issues/646)) ([74595b8](https://github.com/chio-labs/sqlbuild/commit/74595b8d4c7c3d46305ee100f53fe79325d9c9cc))

## [0.100.1](https://github.com/chio-labs/sqlbuild/compare/v0.100.0...v0.100.1) (2026-09-13)


### Bug Fixes

* align scoped macro tests ([#644](https://github.com/chio-labs/sqlbuild/issues/644)) ([b2792c5](https://github.com/chio-labs/sqlbuild/commit/b2792c5d66d568f35bf4cb2378589eb2233e1462))

## [0.100.0](https://github.com/chio-labs/sqlbuild/compare/v0.99.0...v0.100.0) (2026-09-13)


### Features

* group scoped declarations ([#642](https://github.com/chio-labs/sqlbuild/issues/642)) ([ae586be](https://github.com/chio-labs/sqlbuild/commit/ae586bebba9dd6545dcba117b8284df6b0b01ac7))

## [0.99.0](https://github.com/chio-labs/sqlbuild/compare/v0.98.5...v0.99.0) (2026-09-13)


### Features

* wrap model descriptions ([#640](https://github.com/chio-labs/sqlbuild/issues/640)) ([2de9f15](https://github.com/chio-labs/sqlbuild/commit/2de9f1588a1a00b6d84bc851df442b50e77aff22))

## [0.98.5](https://github.com/chio-labs/sqlbuild/compare/v0.98.4...v0.98.5) (2026-09-12)


### Bug Fixes

* restrict redundant self alias fixes ([#638](https://github.com/chio-labs/sqlbuild/issues/638)) ([da2f968](https://github.com/chio-labs/sqlbuild/commit/da2f968042336232064ee480908c5e77b9b2f5ad))

## [0.98.4](https://github.com/chio-labs/sqlbuild/compare/v0.98.3...v0.98.4) (2026-09-12)


### Bug Fixes

* preserve scalar subquery scope ([#636](https://github.com/chio-labs/sqlbuild/issues/636)) ([988dce5](https://github.com/chio-labs/sqlbuild/commit/988dce5bc8eb7d090e9b09eef0a026680ca5a159))

## [0.98.3](https://github.com/chio-labs/sqlbuild/compare/v0.98.2...v0.98.3) (2026-09-12)


### Bug Fixes

* count filtered join references ([#634](https://github.com/chio-labs/sqlbuild/issues/634)) ([7e6ba49](https://github.com/chio-labs/sqlbuild/commit/7e6ba49d13b6a36792fd6451964a8512984db4b8))

## [0.98.2](https://github.com/chio-labs/sqlbuild/compare/v0.98.1...v0.98.2) (2026-09-12)


### Bug Fixes

* withhold unsafe multi-branch case fixes ([#632](https://github.com/chio-labs/sqlbuild/issues/632)) ([87127f2](https://github.com/chio-labs/sqlbuild/commit/87127f2b7d396392074892404e58fcbdbd705c21))

## [0.98.1](https://github.com/chio-labs/sqlbuild/compare/v0.98.0...v0.98.1) (2026-09-12)


### Bug Fixes

* allow typed nulls without nullability metadata ([#630](https://github.com/chio-labs/sqlbuild/issues/630)) ([1354637](https://github.com/chio-labs/sqlbuild/commit/1354637ba60a4d1795887f53c912d24f7c1a1a25))

## [0.98.0](https://github.com/chio-labs/sqlbuild/compare/v0.97.2...v0.98.0) (2026-09-12)


### Features

* support schema-aware partial fixtures ([#628](https://github.com/chio-labs/sqlbuild/issues/628)) ([5384378](https://github.com/chio-labs/sqlbuild/commit/53843785b3e430980ef37ccb8998208948874260))

## [0.97.2](https://github.com/chio-labs/sqlbuild/compare/v0.97.1...v0.97.2) (2026-09-12)


### Performance Improvements

* cache structural lineage graphs ([#626](https://github.com/chio-labs/sqlbuild/issues/626)) ([18bd5cd](https://github.com/chio-labs/sqlbuild/commit/18bd5cd07f2fa0c6d7d798831bbe7aa43357df90))

## [0.97.1](https://github.com/chio-labs/sqlbuild/compare/v0.97.0...v0.97.1) (2026-09-11)


### Bug Fixes

* complete nested scope validation ([#624](https://github.com/chio-labs/sqlbuild/issues/624)) ([f41c00c](https://github.com/chio-labs/sqlbuild/commit/f41c00c9348dd948db30fdf603d60584aa430d02))

## [0.97.0](https://github.com/chio-labs/sqlbuild/compare/v0.96.1...v0.97.0) (2026-09-11)


### Features

* support selector name patterns ([#622](https://github.com/chio-labs/sqlbuild/issues/622)) ([01e19c2](https://github.com/chio-labs/sqlbuild/commit/01e19c250a365f9bc4739f23e4edca9b876327c1))

## [0.96.1](https://github.com/chio-labs/sqlbuild/compare/v0.96.0...v0.96.1) (2026-09-11)


### Bug Fixes

* improve SQL rule accuracy and scoping ([#620](https://github.com/chio-labs/sqlbuild/issues/620)) ([a2f7f85](https://github.com/chio-labs/sqlbuild/commit/a2f7f855126c8e4cf2183146e6d777b0548e508d))

## [0.96.0](https://github.com/chio-labs/sqlbuild/compare/v0.95.0...v0.96.0) (2026-09-11)


### Features

* add deterministic sampling for data diffs ([#618](https://github.com/chio-labs/sqlbuild/issues/618)) ([8ba77ae](https://github.com/chio-labs/sqlbuild/commit/8ba77aeac70e5ffc457d07489f56d7b58b72b819))

## [0.95.0](https://github.com/chio-labs/sqlbuild/compare/v0.94.6...v0.95.0) (2026-09-10)


### Features

* improve native test diagnostics ([#616](https://github.com/chio-labs/sqlbuild/issues/616)) ([44231e7](https://github.com/chio-labs/sqlbuild/commit/44231e79fd82933e2ebdf7da74a2a98e85449dd0))

## [0.94.6](https://github.com/chio-labs/sqlbuild/compare/v0.94.5...v0.94.6) (2026-09-10)


### Bug Fixes

* use one connection for target diffs ([#614](https://github.com/chio-labs/sqlbuild/issues/614)) ([7d009f5](https://github.com/chio-labs/sqlbuild/commit/7d009f5c9d89a6346ce79c46cb3df430aee23b46))

## [0.94.5](https://github.com/chio-labs/sqlbuild/compare/v0.94.4...v0.94.5) (2026-09-10)


### Documentation

* sync simplified benchmark headers ([#611](https://github.com/chio-labs/sqlbuild/issues/611)) ([13e99c9](https://github.com/chio-labs/sqlbuild/commit/13e99c931ae40df3849bcc840422e5e7cd1e0b15))

## [0.94.4](https://github.com/chio-labs/sqlbuild/compare/v0.94.3...v0.94.4) (2026-09-10)


### Documentation

* sync responsive benchmark table ([#609](https://github.com/chio-labs/sqlbuild/issues/609)) ([33d3116](https://github.com/chio-labs/sqlbuild/commit/33d311634bf0731dc229c9d8a5c7ebcb7bb00fab))

## [0.94.3](https://github.com/chio-labs/sqlbuild/compare/v0.94.2...v0.94.3) (2026-09-10)


### Documentation

* sync benchmark guidance ([#607](https://github.com/chio-labs/sqlbuild/issues/607)) ([fd64821](https://github.com/chio-labs/sqlbuild/commit/fd648214bffc36ac990011372a7fd4d4004522c6))

## [0.94.2](https://github.com/chio-labs/sqlbuild/compare/v0.94.1...v0.94.2) (2026-09-10)


### Documentation

* sync rules overview skill ([#605](https://github.com/chio-labs/sqlbuild/issues/605)) ([2d71f57](https://github.com/chio-labs/sqlbuild/commit/2d71f57d3b7206299138a6312e687a449e6d087e))

## [0.94.1](https://github.com/chio-labs/sqlbuild/compare/v0.94.0...v0.94.1) (2026-09-09)


### Bug Fixes

* activate custom rule family prefixes ([#603](https://github.com/chio-labs/sqlbuild/issues/603)) ([665413e](https://github.com/chio-labs/sqlbuild/commit/665413eb0bad3d3fcf7d65d4dd27b33fc10f8b0e))

## [0.94.0](https://github.com/chio-labs/sqlbuild/compare/v0.93.1...v0.94.0) (2026-09-09)


### Features

* integrate configurable compiler rules ([#601](https://github.com/chio-labs/sqlbuild/issues/601)) ([697ff36](https://github.com/chio-labs/sqlbuild/commit/697ff36fe917fcb2c890783df5557d8d997304a1))

## [0.93.1](https://github.com/chio-labs/sqlbuild/compare/v0.93.0...v0.93.1) (2026-09-09)


### Bug Fixes

* render macro declarations safely ([#599](https://github.com/chio-labs/sqlbuild/issues/599)) ([a82cee2](https://github.com/chio-labs/sqlbuild/commit/a82cee20ce140e6410d31d27ebb4c00c6f4293f4))

## [0.93.0](https://github.com/chio-labs/sqlbuild/compare/v0.92.3...v0.93.0) (2026-09-09)


### Features

* expose scoped declarations to macros ([#595](https://github.com/chio-labs/sqlbuild/issues/595)) ([c074918](https://github.com/chio-labs/sqlbuild/commit/c074918b27fafcda7de652a7f23f8556abaef1b7))

## [0.92.3](https://github.com/chio-labs/sqlbuild/compare/v0.92.2...v0.92.3) (2026-09-09)


### Bug Fixes

* use patched polyglot scope validation ([#596](https://github.com/chio-labs/sqlbuild/issues/596)) ([5788959](https://github.com/chio-labs/sqlbuild/commit/5788959de887b4f55159e490e96b8db8554272c2))

## [0.92.2](https://github.com/chio-labs/sqlbuild/compare/v0.92.1...v0.92.2) (2026-09-09)


### Bug Fixes

* attribute failures to exact SQL ([#593](https://github.com/chio-labs/sqlbuild/issues/593)) ([c17a205](https://github.com/chio-labs/sqlbuild/commit/c17a20510c5e79a01461b574fd42ba40e148c057))

## [0.92.1](https://github.com/chio-labs/sqlbuild/compare/v0.92.0...v0.92.1) (2026-09-08)


### Bug Fixes

* quote enforced source identifiers ([#590](https://github.com/chio-labs/sqlbuild/issues/590)) ([9024406](https://github.com/chio-labs/sqlbuild/commit/902440679e6a253f598a36bf84f3cb03928a4b40))

## [0.92.0](https://github.com/chio-labs/sqlbuild/compare/v0.91.4...v0.92.0) (2026-09-08)


### Features

* replace kata with project policy ([#588](https://github.com/chio-labs/sqlbuild/issues/588)) ([18cee6b](https://github.com/chio-labs/sqlbuild/commit/18cee6b888c0eff9db39694d0a0ca728948c002c))

## [0.91.4](https://github.com/chio-labs/sqlbuild/compare/v0.91.3...v0.91.4) (2026-09-08)


### Bug Fixes

* preserve best-effort audit projection ([#582](https://github.com/chio-labs/sqlbuild/issues/582)) ([6c663c1](https://github.com/chio-labs/sqlbuild/commit/6c663c18017dd80705a9ee713d1ea94aa4f3a500))

## [0.91.3](https://github.com/chio-labs/sqlbuild/compare/v0.91.2...v0.91.3) (2026-09-08)


### Bug Fixes

* report contract command progress ([#585](https://github.com/chio-labs/sqlbuild/issues/585)) ([3dae082](https://github.com/chio-labs/sqlbuild/commit/3dae082e37333f793a181cabc22a448ceaab30cd))

## [0.91.2](https://github.com/chio-labs/sqlbuild/compare/v0.91.1...v0.91.2) (2026-09-08)


### Bug Fixes

* render parameterized model types without quotes ([#583](https://github.com/chio-labs/sqlbuild/issues/583)) ([ead4b60](https://github.com/chio-labs/sqlbuild/commit/ead4b60003a194dcd244d7f8dd8bb1e26c22b8da))

## [0.91.1](https://github.com/chio-labs/sqlbuild/compare/v0.91.0...v0.91.1) (2026-09-08)


### Bug Fixes

* preserve timestamp timezone inference ([#580](https://github.com/chio-labs/sqlbuild/issues/580)) ([d596d4c](https://github.com/chio-labs/sqlbuild/commit/d596d4cb076d9f8f78c8c649726e2108f7013af2))

## [0.91.0](https://github.com/chio-labs/sqlbuild/compare/v0.90.5...v0.91.0) (2026-09-07)


### Features

* correlate lifecycle events with orchestrators ([#576](https://github.com/chio-labs/sqlbuild/issues/576)) ([6169cb7](https://github.com/chio-labs/sqlbuild/commit/6169cb73635816524486d912b0ffaa821c3e5f33))

## [0.90.5](https://github.com/chio-labs/sqlbuild/compare/v0.90.4...v0.90.5) (2026-09-07)


### Bug Fixes

* complete audit result projection ([#577](https://github.com/chio-labs/sqlbuild/issues/577)) ([9215dd8](https://github.com/chio-labs/sqlbuild/commit/9215dd8dbf3e523de2d369357ffc9e96259926eb))

## [0.90.4](https://github.com/chio-labs/sqlbuild/compare/v0.90.3...v0.90.4) (2026-09-07)


### Bug Fixes

* honor model SQL analysis opt-outs ([#574](https://github.com/chio-labs/sqlbuild/issues/574)) ([0dbbbda](https://github.com/chio-labs/sqlbuild/commit/0dbbbdaaaddd18243a3902d279e91aa1cdce928b))

## [0.90.3](https://github.com/chio-labs/sqlbuild/compare/v0.90.2...v0.90.3) (2026-09-07)


### Bug Fixes

* preserve contract uncertainty and aliases ([#572](https://github.com/chio-labs/sqlbuild/issues/572)) ([8384308](https://github.com/chio-labs/sqlbuild/commit/8384308c390a76d6a4993612ab197f23ba691220))

## [0.90.2](https://github.com/chio-labs/sqlbuild/compare/v0.90.1...v0.90.2) (2026-09-07)


### Bug Fixes

* quote generated model contract types ([#570](https://github.com/chio-labs/sqlbuild/issues/570)) ([80a6110](https://github.com/chio-labs/sqlbuild/commit/80a6110462fb5acbca0a46c6e052571b99f782c2))

## [0.90.1](https://github.com/chio-labs/sqlbuild/compare/v0.90.0...v0.90.1) (2026-09-07)


### Bug Fixes

* retain shared source contract edits ([#568](https://github.com/chio-labs/sqlbuild/issues/568)) ([9f90f1f](https://github.com/chio-labs/sqlbuild/commit/9f90f1f6b5800cae554df5ef0e87f805b75b8caa))

## [0.90.0](https://github.com/chio-labs/sqlbuild/compare/v0.89.1...v0.90.0) (2026-09-07)


### Features

* bind SQL columns and adopt contracts ([#564](https://github.com/chio-labs/sqlbuild/issues/564)) ([e8e032f](https://github.com/chio-labs/sqlbuild/commit/e8e032f9df275554ed49b6b70fa49272dd61516e))

## [0.89.1](https://github.com/chio-labs/sqlbuild/compare/v0.89.0...v0.89.1) (2026-09-07)


### Bug Fixes

* speed up selected lint and unblock formatting ([#565](https://github.com/chio-labs/sqlbuild/issues/565)) ([ab96142](https://github.com/chio-labs/sqlbuild/commit/ab96142e58373194ad43e2d5e44c468ead8d439b))

## [0.89.0](https://github.com/chio-labs/sqlbuild/compare/v0.88.0...v0.89.0) (2026-09-07)


### Features

* support focused project compilation ([#562](https://github.com/chio-labs/sqlbuild/issues/562)) ([aed7170](https://github.com/chio-labs/sqlbuild/commit/aed717005d01ef15b8760021e7cc82db412cb567))

## [0.88.0](https://github.com/chio-labs/sqlbuild/compare/v0.87.3...v0.88.0) (2026-09-07)


### Features

* add sqb --version flag ([#560](https://github.com/chio-labs/sqlbuild/issues/560)) ([dd3f0d7](https://github.com/chio-labs/sqlbuild/commit/dd3f0d7b1845ebf130ca785e143098bba0cf6314))

## [0.87.3](https://github.com/chio-labs/sqlbuild/compare/v0.87.2...v0.87.3) (2026-09-06)


### Bug Fixes

* lint generic audits and accelerate large projects ([#558](https://github.com/chio-labs/sqlbuild/issues/558)) ([b8dca63](https://github.com/chio-labs/sqlbuild/commit/b8dca635e3788c3fe73b7be493141d69a99e7327))

## [0.87.2](https://github.com/chio-labs/sqlbuild/compare/v0.87.1...v0.87.2) (2026-09-06)


### Bug Fixes

* batch command output capture ([#556](https://github.com/chio-labs/sqlbuild/issues/556)) ([4bed50c](https://github.com/chio-labs/sqlbuild/commit/4bed50ca4946b66b49581604c49213cb123d8f06))

## [0.87.1](https://github.com/chio-labs/sqlbuild/compare/v0.87.0...v0.87.1) (2026-09-06)


### Bug Fixes

* report measurement warnings correctly in Dagster ([#554](https://github.com/chio-labs/sqlbuild/issues/554)) ([77530f4](https://github.com/chio-labs/sqlbuild/commit/77530f42d5404e3e0ac735c7f45fb8bfb143cb82))

## [0.87.0](https://github.com/chio-labs/sqlbuild/compare/v0.86.0...v0.87.0) (2026-09-06)


### Features

* complete native lint and safe fixes ([#552](https://github.com/chio-labs/sqlbuild/issues/552)) ([452cc28](https://github.com/chio-labs/sqlbuild/commit/452cc282367cf1e78c759c0f6bdf75765d7c4bef))

## [0.86.0](https://github.com/chio-labs/sqlbuild/compare/v0.85.0...v0.86.0) (2026-09-06)


### Features

* add actionable native lint diagnostics ([#550](https://github.com/chio-labs/sqlbuild/issues/550)) ([2c215d9](https://github.com/chio-labs/sqlbuild/commit/2c215d9ce541e113e39ed12d5293adfaa866ddb1))

## [0.85.0](https://github.com/chio-labs/sqlbuild/compare/v0.84.0...v0.85.0) (2026-09-06)


### Features

* make Dagster integration translator-native ([#548](https://github.com/chio-labs/sqlbuild/issues/548)) ([9fa32ff](https://github.com/chio-labs/sqlbuild/commit/9fa32ffee7f6aaa123a0ea7e37982a561d828af8))

## [0.84.0](https://github.com/chio-labs/sqlbuild/compare/v0.83.4...v0.84.0) (2026-09-06)


### Features

* replace Sqruff with native SQL lint and format ([#546](https://github.com/chio-labs/sqlbuild/issues/546)) ([e553caa](https://github.com/chio-labs/sqlbuild/commit/e553caaa5adc4f98b4f94b7abd5bb444ad499c49))

## [0.83.4](https://github.com/chio-labs/sqlbuild/compare/v0.83.3...v0.83.4) (2026-09-06)


### Performance Improvements

* add Dagster-shaped compile guard ([#544](https://github.com/chio-labs/sqlbuild/issues/544)) ([a1fe6e7](https://github.com/chio-labs/sqlbuild/commit/a1fe6e7b3f9259f01cebf1af72dbe1bd09b955a4))

## [0.83.3](https://github.com/chio-labs/sqlbuild/compare/v0.83.2...v0.83.3) (2026-09-06)


### Bug Fixes

* reject Python outside supported project roots ([#542](https://github.com/chio-labs/sqlbuild/issues/542)) ([31030e7](https://github.com/chio-labs/sqlbuild/commit/31030e745715cf0cea5468c4b73350057471e1b5))

## [0.83.2](https://github.com/chio-labs/sqlbuild/compare/v0.83.1...v0.83.2) (2026-09-06)


### Bug Fixes

* include required audit definition metadata in results and events ([#540](https://github.com/chio-labs/sqlbuild/issues/540)) ([b2c0819](https://github.com/chio-labs/sqlbuild/commit/b2c0819ac6e4df0bc6b30bf43eda1d560ac35ed5))

## [0.83.1](https://github.com/chio-labs/sqlbuild/compare/v0.83.0...v0.83.1) (2026-09-06)


### Performance Improvements

* cache unchanged compile artifacts ([#538](https://github.com/chio-labs/sqlbuild/issues/538)) ([0affb0c](https://github.com/chio-labs/sqlbuild/commit/0affb0c2ef273af6200995a760e3852d63c9d04a))

## [0.83.0](https://github.com/chio-labs/sqlbuild/compare/v0.82.6...v0.83.0) (2026-09-06)


### Features

* add measurement audits, audit factories, result history, and audit lifecycle events ([#532](https://github.com/chio-labs/sqlbuild/issues/532)) ([3028406](https://github.com/chio-labs/sqlbuild/commit/3028406c634694dd0aefcc7df01bf873c681557e))

## [0.82.6](https://github.com/chio-labs/sqlbuild/compare/v0.82.5...v0.82.6) (2026-09-05)


### Bug Fixes

* preserve adapter SQL in native tests ([#535](https://github.com/chio-labs/sqlbuild/issues/535)) ([c7ab2d6](https://github.com/chio-labs/sqlbuild/commit/c7ab2d6d9a82ad5d810542e91d9046e2e6b509c0))

## [0.82.5](https://github.com/chio-labs/sqlbuild/compare/v0.82.4...v0.82.5) (2026-09-05)


### Bug Fixes

* bound and accelerate SQL test compilation ([#533](https://github.com/chio-labs/sqlbuild/issues/533)) ([0e0eff9](https://github.com/chio-labs/sqlbuild/commit/0e0eff913d9d9290fe4f3e3bd806ff3be93c4fa7))

## [0.82.4](https://github.com/chio-labs/sqlbuild/compare/v0.82.3...v0.82.4) (2026-09-05)


### Bug Fixes

* run chained SQL tests concurrently ([#530](https://github.com/chio-labs/sqlbuild/issues/530)) ([08cb4c8](https://github.com/chio-labs/sqlbuild/commit/08cb4c8196d61919d1baf50b84281247bbb19230))

## [0.82.3](https://github.com/chio-labs/sqlbuild/compare/v0.82.2...v0.82.3) (2026-09-05)


### Bug Fixes

* preserve incremental target column types ([#528](https://github.com/chio-labs/sqlbuild/issues/528)) ([ec8fb6f](https://github.com/chio-labs/sqlbuild/commit/ec8fb6f5e892710f3a7321746cc13c05a2a98f11))

## [0.82.2](https://github.com/chio-labs/sqlbuild/compare/v0.82.1...v0.82.2) (2026-09-04)


### Bug Fixes

* harden typed seams for durations, node kinds, destinations, config, severity, and state literals ([#526](https://github.com/chio-labs/sqlbuild/issues/526)) ([ca965b7](https://github.com/chio-labs/sqlbuild/commit/ca965b78f524ac9cb62321e7a916fbf49d2b271c))

## [0.82.1](https://github.com/chio-labs/sqlbuild/compare/v0.82.0...v0.82.1) (2026-09-04)


### Bug Fixes

* record source freshness observations in UTC ([#522](https://github.com/chio-labs/sqlbuild/issues/522)) ([a828f3a](https://github.com/chio-labs/sqlbuild/commit/a828f3a76d2e377c74487c42742d64d4ab92fbe2))

## [0.82.0](https://github.com/chio-labs/sqlbuild/compare/v0.81.2...v0.82.0) (2026-09-04)


### Features

* separate typed command output sinks ([#523](https://github.com/chio-labs/sqlbuild/issues/523)) ([ac554f1](https://github.com/chio-labs/sqlbuild/commit/ac554f152929333b3afd3a2f1eb6a11964739b2a))

## [0.81.2](https://github.com/chio-labs/sqlbuild/compare/v0.81.1...v0.81.2) (2026-09-04)


### Bug Fixes

* show SQL test difference samples ([#520](https://github.com/chio-labs/sqlbuild/issues/520)) ([627ab95](https://github.com/chio-labs/sqlbuild/commit/627ab95fe13b63ed6ffa308120f006a446042eeb))

## [0.81.1](https://github.com/chio-labs/sqlbuild/compare/v0.81.0...v0.81.1) (2026-09-04)


### Bug Fixes

* release loader decimal acceptance and UTC cursor normalization ([#517](https://github.com/chio-labs/sqlbuild/issues/517)) ([6d621d1](https://github.com/chio-labs/sqlbuild/commit/6d621d141f084ff1eb7dcbce06d8fc374cabd9f7))

## [0.81.0](https://github.com/chio-labs/sqlbuild/compare/v0.80.2...v0.81.0) (2026-09-04)


### Features

* add live statement observability, output capture, and typed cursor algebra ([#514](https://github.com/chio-labs/sqlbuild/issues/514)) ([cce6a79](https://github.com/chio-labs/sqlbuild/commit/cce6a795a81cdd5468cdbeb230a955f9c9a9bbc5))

## [0.80.2](https://github.com/chio-labs/sqlbuild/compare/v0.80.1...v0.80.2) (2026-09-04)


### Bug Fixes

* canonicalize cursor boundaries and isolate integration failures ([#512](https://github.com/chio-labs/sqlbuild/issues/512)) ([1d48a23](https://github.com/chio-labs/sqlbuild/commit/1d48a230d5cec7d42138f5661884318cbc7bba75))

## [0.80.1](https://github.com/chio-labs/sqlbuild/compare/v0.80.0...v0.80.1) (2026-09-04)


### Bug Fixes

* preserve capped microbatch cursor boundaries ([#510](https://github.com/chio-labs/sqlbuild/issues/510)) ([9197813](https://github.com/chio-labs/sqlbuild/commit/91978132b52b6f4a0d1bebad733742ae36999474))

## [0.80.0](https://github.com/chio-labs/sqlbuild/compare/v0.79.0...v0.80.0) (2026-09-03)


### Features

* add watermark microbatch cap policies ([#508](https://github.com/chio-labs/sqlbuild/issues/508)) ([1b44742](https://github.com/chio-labs/sqlbuild/commit/1b447423729a289f04bbb543261dd02118856e18))

## [0.79.0](https://github.com/chio-labs/sqlbuild/compare/v0.78.0...v0.79.0) (2026-09-03)


### Features

* enforce canonical native project contracts ([#506](https://github.com/chio-labs/sqlbuild/issues/506)) ([500aae8](https://github.com/chio-labs/sqlbuild/commit/500aae8778293b5aee5cfedec40aa45ce36c921b))

## [0.78.0](https://github.com/chio-labs/sqlbuild/compare/v0.77.2...v0.78.0) (2026-09-03)


### Features

* redesign microbatch cursor semantics ([#504](https://github.com/chio-labs/sqlbuild/issues/504)) ([c438447](https://github.com/chio-labs/sqlbuild/commit/c438447541f8131b8da2ce32ee4877775f7a335d))

## [0.77.2](https://github.com/chio-labs/sqlbuild/compare/v0.77.1...v0.77.2) (2026-09-03)


### Bug Fixes

* preserve attached audit instance names ([#502](https://github.com/chio-labs/sqlbuild/issues/502)) ([6c19882](https://github.com/chio-labs/sqlbuild/commit/6c198829b61def6f1aee8a5ff5f3290f097b7fbe))

## [0.77.1](https://github.com/chio-labs/sqlbuild/compare/v0.77.0...v0.77.1) (2026-09-03)


### Bug Fixes

* restore Dagster integration contracts ([#500](https://github.com/chio-labs/sqlbuild/issues/500)) ([c02cfd0](https://github.com/chio-labs/sqlbuild/commit/c02cfd00feb3dfaccb54f4040666f6dc720c23df))

## [0.77.0](https://github.com/chio-labs/sqlbuild/compare/v0.76.9...v0.77.0) (2026-09-03)


### Features

* add causal microbatch replay propagation ([#498](https://github.com/chio-labs/sqlbuild/issues/498)) ([9c49381](https://github.com/chio-labs/sqlbuild/commit/9c493817d97815873c0efde9effed6d83d2f517b))

## [0.76.9](https://github.com/chio-labs/sqlbuild/compare/v0.76.8...v0.76.9) (2026-09-03)


### Bug Fixes

* collect standalone audit execution errors ([#496](https://github.com/chio-labs/sqlbuild/issues/496)) ([b4d196c](https://github.com/chio-labs/sqlbuild/commit/b4d196c1726debb6d4ac9eea5e959a0a792ac326))

## [0.76.8](https://github.com/chio-labs/sqlbuild/compare/v0.76.7...v0.76.8) (2026-09-03)


### Bug Fixes

* install skills at repository root ([#494](https://github.com/chio-labs/sqlbuild/issues/494)) ([cdd1ea5](https://github.com/chio-labs/sqlbuild/commit/cdd1ea56991d6ca86184128fad7a952ae46d2fc2))

## [0.76.7](https://github.com/chio-labs/sqlbuild/compare/v0.76.6...v0.76.7) (2026-09-03)


### Bug Fixes

* add bounded standalone audit concurrency ([#492](https://github.com/chio-labs/sqlbuild/issues/492)) ([16af9a4](https://github.com/chio-labs/sqlbuild/commit/16af9a4aecde35c27acd1e582b126ffcf08b2663))

## [0.76.6](https://github.com/chio-labs/sqlbuild/compare/v0.76.5...v0.76.6) (2026-09-03)


### Bug Fixes

* avoid build planning for focused commands ([#490](https://github.com/chio-labs/sqlbuild/issues/490)) ([6e2a82d](https://github.com/chio-labs/sqlbuild/commit/6e2a82d1b061cc6d520ea62078b10b3dee043a46))

## [0.76.5](https://github.com/chio-labs/sqlbuild/compare/v0.76.4...v0.76.5) (2026-09-03)


### Bug Fixes

* make execution history persistence explicit ([#488](https://github.com/chio-labs/sqlbuild/issues/488)) ([8f2928d](https://github.com/chio-labs/sqlbuild/commit/8f2928db95486512a0898eae255c7ae3af4b80c6))

## [0.76.4](https://github.com/chio-labs/sqlbuild/compare/v0.76.3...v0.76.4) (2026-09-03)


### Bug Fixes

* preserve grants during table type conversion ([#486](https://github.com/chio-labs/sqlbuild/issues/486)) ([55c866c](https://github.com/chio-labs/sqlbuild/commit/55c866cbe03a72431b1195c531af232a82a86527))

## [0.76.3](https://github.com/chio-labs/sqlbuild/compare/v0.76.2...v0.76.3) (2026-09-03)


### Bug Fixes

* remove execution observability compatibility shims ([#483](https://github.com/chio-labs/sqlbuild/issues/483)) ([eefccf6](https://github.com/chio-labs/sqlbuild/commit/eefccf6cf2dd3b66b7194eb43e5897693918bb50))

## [0.76.2](https://github.com/chio-labs/sqlbuild/compare/v0.76.1...v0.76.2) (2026-09-03)


### Bug Fixes

* align clone progress output ([#474](https://github.com/chio-labs/sqlbuild/issues/474)) ([0031034](https://github.com/chio-labs/sqlbuild/commit/0031034763344b88cb883e30097a00941cb02ba2))

## [0.76.1](https://github.com/chio-labs/sqlbuild/compare/v0.76.0...v0.76.1) (2026-09-03)


### Bug Fixes

* separate audit dependencies from model scheduling ([#481](https://github.com/chio-labs/sqlbuild/issues/481)) ([8fe5e30](https://github.com/chio-labs/sqlbuild/commit/8fe5e301ceea48d5d5a851f7e043c3ef7129e345))

## [0.76.0](https://github.com/chio-labs/sqlbuild/compare/v0.75.1...v0.76.0) (2026-09-02)


### Features

* add execution observability foundation ([#479](https://github.com/chio-labs/sqlbuild/issues/479)) ([80ee9a9](https://github.com/chio-labs/sqlbuild/commit/80ee9a9f601e771c720b881057743776a04ffae8))

## [0.75.1](https://github.com/chio-labs/sqlbuild/compare/v0.75.0...v0.75.1) (2026-09-02)


### Bug Fixes

* scope Dagster check-only execution ([#477](https://github.com/chio-labs/sqlbuild/issues/477)) ([ba43f41](https://github.com/chio-labs/sqlbuild/commit/ba43f41a597e0208d3a52eeb9a941eb13c7aa566))

## [0.75.0](https://github.com/chio-labs/sqlbuild/compare/v0.74.4...v0.75.0) (2026-09-02)


### Features

* add explicit column contract mode ([#475](https://github.com/chio-labs/sqlbuild/issues/475)) ([62c7724](https://github.com/chio-labs/sqlbuild/commit/62c7724870de760124734d0e67e4a063baa0900b))

## [0.74.4](https://github.com/chio-labs/sqlbuild/compare/v0.74.3...v0.74.4) (2026-09-02)


### Bug Fixes

* defer inferred watermark columns to warehouse ([#472](https://github.com/chio-labs/sqlbuild/issues/472)) ([e77283b](https://github.com/chio-labs/sqlbuild/commit/e77283b69d2d08683c505ddf5ab3c75033cb3ef0))

## [0.74.3](https://github.com/chio-labs/sqlbuild/compare/v0.74.2...v0.74.3) (2026-09-02)


### Bug Fixes

* align incremental writes by column name ([#470](https://github.com/chio-labs/sqlbuild/issues/470)) ([361ab15](https://github.com/chio-labs/sqlbuild/commit/361ab15deb857e711746e324f1b11fa657a30a3a))

## [0.74.2](https://github.com/chio-labs/sqlbuild/compare/v0.74.1...v0.74.2) (2026-09-02)


### Bug Fixes

* allow zero-day future cursor caps ([#468](https://github.com/chio-labs/sqlbuild/issues/468)) ([c6cad5e](https://github.com/chio-labs/sqlbuild/commit/c6cad5e65ca3c483334fc1c3b6d57d82afc8da34))

## [0.74.1](https://github.com/chio-labs/sqlbuild/compare/v0.74.0...v0.74.1) (2026-09-02)


### Documentation

* clarify automated delivery workflow ([#466](https://github.com/chio-labs/sqlbuild/issues/466)) ([b11048d](https://github.com/chio-labs/sqlbuild/commit/b11048dea014ba8b73db77f7fca568ff0a3777a9))

## [0.74.0](https://github.com/chio-labs/sqlbuild/compare/v0.73.0...v0.74.0) (2026-09-02)


### Features

* bound automatic cursor starts ([#464](https://github.com/chio-labs/sqlbuild/issues/464)) ([5b1d19a](https://github.com/chio-labs/sqlbuild/commit/5b1d19a196cc13fc391e2a689b3669e6406e7ec8))

## [0.73.0](https://github.com/chio-labs/sqlbuild/compare/v0.72.2...v0.73.0) (2026-09-01)


### Features

* add configurable microbatch limits ([#462](https://github.com/chio-labs/sqlbuild/issues/462)) ([5a82b36](https://github.com/chio-labs/sqlbuild/commit/5a82b363439871fb989a72a6f0d385fce4493a91))

## [0.72.2](https://github.com/chio-labs/sqlbuild/compare/v0.72.1...v0.72.2) (2026-09-01)


### Bug Fixes

* bound implausible future cursor watermarks ([#460](https://github.com/chio-labs/sqlbuild/issues/460)) ([cb22a2f](https://github.com/chio-labs/sqlbuild/commit/cb22a2fa9499d0ae5ae4df3bf62809e769bc9983))

## [0.72.1](https://github.com/chio-labs/sqlbuild/compare/v0.72.0...v0.72.1) (2026-09-01)


### Bug Fixes

* scope cursor validation to selected models ([#458](https://github.com/chio-labs/sqlbuild/issues/458)) ([bb0c99a](https://github.com/chio-labs/sqlbuild/commit/bb0c99aa6bac6fc263b30c6a745757461e97169f))

## [0.72.0](https://github.com/chio-labs/sqlbuild/compare/v0.71.6...v0.72.0) (2026-09-01)


### Features

* separate cursor filter and watermark inputs ([#456](https://github.com/chio-labs/sqlbuild/issues/456)) ([2296306](https://github.com/chio-labs/sqlbuild/commit/22963069e173f909255ef7d345deed2c479e510d))

## [0.71.6](https://github.com/chio-labs/sqlbuild/compare/v0.71.5...v0.71.6) (2026-09-01)


### Bug Fixes

* exclude views from table type conversion planning ([#454](https://github.com/chio-labs/sqlbuild/issues/454)) ([416550a](https://github.com/chio-labs/sqlbuild/commit/416550ad5c59990bc84ee1fc3975e962e3a582dd))

## [0.71.5](https://github.com/chio-labs/sqlbuild/compare/v0.71.4...v0.71.5) (2026-09-01)


### Bug Fixes

* execute cursor bound inspections per physical relation ([#452](https://github.com/chio-labs/sqlbuild/issues/452)) ([8074020](https://github.com/chio-labs/sqlbuild/commit/8074020378ee56854f3d45fa4685a1f1fffe689c))

## [0.71.4](https://github.com/chio-labs/sqlbuild/compare/v0.71.3...v0.71.4) (2026-09-01)


### Documentation

* refresh declaration scope guidance ([#450](https://github.com/chio-labs/sqlbuild/issues/450)) ([8499c6e](https://github.com/chio-labs/sqlbuild/commit/8499c6e52f07e30ddc6cdee023935f24fe4c548d))

## [0.71.3](https://github.com/chio-labs/sqlbuild/compare/v0.71.2...v0.71.3) (2026-08-31)


### Bug Fixes

* suppress false removals for unresolved stars ([#448](https://github.com/chio-labs/sqlbuild/issues/448)) ([a4955e6](https://github.com/chio-labs/sqlbuild/commit/a4955e6d8c27b8751cde674c60dbf90a3bb52b8b))

## [0.71.2](https://github.com/chio-labs/sqlbuild/compare/v0.71.1...v0.71.2) (2026-08-31)


### Bug Fixes

* derive serial microbatch progress from the target cursor ([#444](https://github.com/chio-labs/sqlbuild/issues/444)) ([79eab16](https://github.com/chio-labs/sqlbuild/commit/79eab1660a360963fc997acb53a04922ead93c54))

## [0.71.1](https://github.com/chio-labs/sqlbuild/compare/v0.71.0...v0.71.1) (2026-08-31)


### Bug Fixes

* add scopes enforce_placement flag for staged policy adoption ([#442](https://github.com/chio-labs/sqlbuild/issues/442)) ([262922e](https://github.com/chio-labs/sqlbuild/commit/262922e8f1735532b8242897ba725c44522b3b6a))

## [0.71.0](https://github.com/chio-labs/sqlbuild/compare/v0.70.0...v0.71.0) (2026-08-31)


### Features

* rebuild microbatch and snapshot full refresh aside and swap ([#440](https://github.com/chio-labs/sqlbuild/issues/440)) ([69eb2fd](https://github.com/chio-labs/sqlbuild/commit/69eb2fda787c6e3584ea51f8ec5d0553dc215848))

## [0.70.0](https://github.com/chio-labs/sqlbuild/compare/v0.69.0...v0.70.0) (2026-08-31)


### Features

* manage Snowflake table type declaratively with copy-swap conversion ([#438](https://github.com/chio-labs/sqlbuild/issues/438)) ([8b1db2f](https://github.com/chio-labs/sqlbuild/commit/8b1db2f1739c1469ec20cc38c499706fdd467153))

## [0.69.0](https://github.com/chio-labs/sqlbuild/compare/v0.68.0...v0.69.0) (2026-08-31)


### Features

* remove archive machinery and make direct janitor report-only ([#436](https://github.com/chio-labs/sqlbuild/issues/436)) ([bee3aa9](https://github.com/chio-labs/sqlbuild/commit/bee3aa98e32d32a0f3efb0a6c27b512ab80d5814))

## [0.68.0](https://github.com/chio-labs/sqlbuild/compare/v0.67.2...v0.68.0) (2026-08-31)


### Features

* add declarative retention and reversible direct cleanup ([#434](https://github.com/chio-labs/sqlbuild/issues/434)) ([2f66df8](https://github.com/chio-labs/sqlbuild/commit/2f66df8c6907f7b8244e6ca0f77f96ab55cc9322))

## [0.67.2](https://github.com/chio-labs/sqlbuild/compare/v0.67.1...v0.67.2) (2026-08-31)


### Bug Fixes

* resolve placement anchors by fixed point and require explicit declaration scope ([#432](https://github.com/chio-labs/sqlbuild/issues/432)) ([58f4c7e](https://github.com/chio-labs/sqlbuild/commit/58f4c7ef1569ff662372b3c58adc74436090254c))

## [0.67.1](https://github.com/chio-labs/sqlbuild/compare/v0.67.0...v0.67.1) (2026-08-31)


### Bug Fixes

* keep Dagster failure metadata concise ([#429](https://github.com/chio-labs/sqlbuild/issues/429)) ([38e7362](https://github.com/chio-labs/sqlbuild/commit/38e736223f1ca3a42c0c8985a5afda4880b729b1))

## [0.67.0](https://github.com/chio-labs/sqlbuild/compare/v0.66.6...v0.67.0) (2026-08-31)


### Features

* enforce declaration and Kata owner layouts ([#428](https://github.com/chio-labs/sqlbuild/issues/428)) ([5bd8286](https://github.com/chio-labs/sqlbuild/commit/5bd8286bbf330d64d51314afe28a82d1d7eaad1c))

## [0.66.6](https://github.com/chio-labs/sqlbuild/compare/v0.66.5...v0.66.6) (2026-08-31)


### Bug Fixes

* match dbt model full-refresh semantics ([#422](https://github.com/chio-labs/sqlbuild/issues/422)) ([f5340ce](https://github.com/chio-labs/sqlbuild/commit/f5340ce372260488f056a05256492f863a3b01f2))

## [0.66.5](https://github.com/chio-labs/sqlbuild/compare/v0.66.4...v0.66.5) (2026-08-30)


### Bug Fixes

* add bounded build runtime diagnostics ([#425](https://github.com/chio-labs/sqlbuild/issues/425)) ([e7b0714](https://github.com/chio-labs/sqlbuild/commit/e7b0714fd6aeda4512d34e15e171d6fc1761f8e7))

## [0.66.4](https://github.com/chio-labs/sqlbuild/compare/v0.66.3...v0.66.4) (2026-08-30)


### Bug Fixes

* report resolved build run context ([#423](https://github.com/chio-labs/sqlbuild/issues/423)) ([db0c47b](https://github.com/chio-labs/sqlbuild/commit/db0c47b735de12ffa9fb343c5c9354aab24b9628))

## [0.66.3](https://github.com/chio-labs/sqlbuild/compare/v0.66.2...v0.66.3) (2026-08-30)


### Bug Fixes

* enrich Dagster non-SQL asset descriptions ([#420](https://github.com/chio-labs/sqlbuild/issues/420)) ([b84bc36](https://github.com/chio-labs/sqlbuild/commit/b84bc360a1fdf408dcc786eb8ba24d6bf8dd0608))

## [0.66.2](https://github.com/chio-labs/sqlbuild/compare/v0.66.1...v0.66.2) (2026-08-30)


### Bug Fixes

* qualify Snowflake cost query history database ([#418](https://github.com/chio-labs/sqlbuild/issues/418)) ([3c748fb](https://github.com/chio-labs/sqlbuild/commit/3c748fba975c7269fbb8fdee06bbcb6cf075d3fd))

## [0.66.1](https://github.com/chio-labs/sqlbuild/compare/v0.66.0...v0.66.1) (2026-08-30)


### Bug Fixes

* load empty seed fields as null ([#416](https://github.com/chio-labs/sqlbuild/issues/416)) ([0506f4e](https://github.com/chio-labs/sqlbuild/commit/0506f4e7dd0f813b14e63586510f685ed2a3346b))

## [0.66.0](https://github.com/chio-labs/sqlbuild/compare/v0.65.6...v0.66.0) (2026-08-30)


### Features

* make debug include verbose output ([#414](https://github.com/chio-labs/sqlbuild/issues/414)) ([9a62459](https://github.com/chio-labs/sqlbuild/commit/9a6245941dba3a4f5c53e0f42c7262322ee1c57b))

## [0.65.6](https://github.com/chio-labs/sqlbuild/compare/v0.65.5...v0.65.6) (2026-08-30)


### Bug Fixes

* preserve Dagster compute stdout ([#412](https://github.com/chio-labs/sqlbuild/issues/412)) ([858b486](https://github.com/chio-labs/sqlbuild/commit/858b4869212bbc71172ecda6171847881d9d9c26))

## [0.65.5](https://github.com/chio-labs/sqlbuild/compare/v0.65.4...v0.65.5) (2026-08-30)


### Bug Fixes

* stream SQLBuild execution events live ([#410](https://github.com/chio-labs/sqlbuild/issues/410)) ([b22a47d](https://github.com/chio-labs/sqlbuild/commit/b22a47d4dd446aa6b1c970604d1fe93fc963983e))

## [0.65.4](https://github.com/chio-labs/sqlbuild/compare/v0.65.3...v0.65.4) (2026-08-30)


### Bug Fixes

* make clone dependency outcomes explicit ([#408](https://github.com/chio-labs/sqlbuild/issues/408)) ([34c54b2](https://github.com/chio-labs/sqlbuild/commit/34c54b26e5185abd1be9f5df336242faaf0459fe))

## [0.65.3](https://github.com/chio-labs/sqlbuild/compare/v0.65.2...v0.65.3) (2026-08-30)


### Bug Fixes

* stream SQLBuild output to Dagster logs ([#406](https://github.com/chio-labs/sqlbuild/issues/406)) ([df6148a](https://github.com/chio-labs/sqlbuild/commit/df6148a35c362ca2c0f0c101939d0cc1397c1139))

## [0.65.2](https://github.com/chio-labs/sqlbuild/compare/v0.65.1...v0.65.2) (2026-08-30)


### Bug Fixes

* avoid implicit Snowflake role switching ([#404](https://github.com/chio-labs/sqlbuild/issues/404)) ([77d6297](https://github.com/chio-labs/sqlbuild/commit/77d629786ed71d63f0960a338cd22f6ed6030084))

## [0.65.1](https://github.com/chio-labs/sqlbuild/compare/v0.65.0...v0.65.1) (2026-08-30)


### Bug Fixes

* support restricted Snowflake role sessions ([#402](https://github.com/chio-labs/sqlbuild/issues/402)) ([ce7666b](https://github.com/chio-labs/sqlbuild/commit/ce7666bddbba5b3d48954dadfc6988f4560c1d3c))

## [0.65.0](https://github.com/chio-labs/sqlbuild/compare/v0.64.0...v0.65.0) (2026-08-30)


### Features

* separate connections from target namespaces ([#399](https://github.com/chio-labs/sqlbuild/issues/399)) ([99b58f6](https://github.com/chio-labs/sqlbuild/commit/99b58f6eb91648193c6e1ccf10cc2b9429eb032e))

## [0.64.0](https://github.com/chio-labs/sqlbuild/compare/v0.63.8...v0.64.0) (2026-08-29)


### Features

* support glob path defaults ([#395](https://github.com/chio-labs/sqlbuild/issues/395)) ([717d57f](https://github.com/chio-labs/sqlbuild/commit/717d57fad586b86608b091b3752d1a9d59e991b3))

## [0.63.8](https://github.com/chio-labs/sqlbuild/compare/v0.63.7...v0.63.8) (2026-08-29)


### Bug Fixes

* require named targets to declare schema strategy ([#393](https://github.com/chio-labs/sqlbuild/issues/393)) ([e823e1c](https://github.com/chio-labs/sqlbuild/commit/e823e1c9c38edc000e2318412b5f8384e673116d))

## [0.63.7](https://github.com/chio-labs/sqlbuild/compare/v0.63.6...v0.63.7) (2026-08-29)


### Bug Fixes

* require explicit warehouse write schemas ([#391](https://github.com/chio-labs/sqlbuild/issues/391)) ([253303e](https://github.com/chio-labs/sqlbuild/commit/253303ee2ba48cdbb1fbcba63dc6b2612ec7a39e))

## [0.63.6](https://github.com/chio-labs/sqlbuild/compare/v0.63.5...v0.63.6) (2026-08-29)


### Bug Fixes

* add seed and function namespace defaults ([#389](https://github.com/chio-labs/sqlbuild/issues/389)) ([318b5d4](https://github.com/chio-labs/sqlbuild/commit/318b5d425e2a8fc76f23932f5ed81fa9c08b6b28))

## [0.63.5](https://github.com/chio-labs/sqlbuild/compare/v0.63.4...v0.63.5) (2026-08-29)


### Bug Fixes

* preserve logical schemas across clone targets ([#387](https://github.com/chio-labs/sqlbuild/issues/387)) ([8bdb79d](https://github.com/chio-labs/sqlbuild/commit/8bdb79dec4af835b08838e39f41cd271955438aa))

## [0.63.4](https://github.com/chio-labs/sqlbuild/compare/v0.63.3...v0.63.4) (2026-08-29)


### Bug Fixes

* **snowflake:** disable secondary roles by default ([#385](https://github.com/chio-labs/sqlbuild/issues/385)) ([1f7457b](https://github.com/chio-labs/sqlbuild/commit/1f7457b3cfd70bd928dd1a037adcc974d6bec68f))

## [0.63.3](https://github.com/chio-labs/sqlbuild/compare/v0.63.2...v0.63.3) (2026-08-29)


### Bug Fixes

* enrich Dagster metadata and Snowflake inference ([#383](https://github.com/chio-labs/sqlbuild/issues/383)) ([9bcc4d3](https://github.com/chio-labs/sqlbuild/commit/9bcc4d36290e0fdcca1e6cef5dac74f718252a82))

## [0.63.2](https://github.com/chio-labs/sqlbuild/compare/v0.63.1...v0.63.2) (2026-08-28)


### Bug Fixes

* **snowflake:** complete cost and accelerate planning ([#380](https://github.com/chio-labs/sqlbuild/issues/380)) ([003d08f](https://github.com/chio-labs/sqlbuild/commit/003d08f5f0e50ba855b9c36dff0e404d6c166f8a))

## [0.63.1](https://github.com/chio-labs/sqlbuild/compare/v0.63.0...v0.63.1) (2026-08-28)


### Bug Fixes

* **snowflake:** use local timestamps for query history ([#378](https://github.com/chio-labs/sqlbuild/issues/378)) ([0a1b39c](https://github.com/chio-labs/sqlbuild/commit/0a1b39c8323ee39516232ef68e2e2250160f2771))

## [0.63.0](https://github.com/chio-labs/sqlbuild/compare/v0.62.2...v0.63.0) (2026-08-27)


### Features

* **macros:** restore Python composition ([#376](https://github.com/chio-labs/sqlbuild/issues/376)) ([b43eac7](https://github.com/chio-labs/sqlbuild/commit/b43eac784e7341473996a77324cd5607f68f3313))

## [0.62.2](https://github.com/chio-labs/sqlbuild/compare/v0.62.1...v0.62.2) (2026-08-27)


### Documentation

* **skills:** simplify declaration entry points ([#374](https://github.com/chio-labs/sqlbuild/issues/374)) ([c9a92dc](https://github.com/chio-labs/sqlbuild/commit/c9a92dce72b52196018b29c12a4160c7a1944ef5))

## [0.62.1](https://github.com/chio-labs/sqlbuild/compare/v0.62.0...v0.62.1) (2026-08-27)


### Documentation

* **skills:** restructure declaration scopes guidance ([#372](https://github.com/chio-labs/sqlbuild/issues/372)) ([73a26c4](https://github.com/chio-labs/sqlbuild/commit/73a26c4cd3cc873d0f84f8e087979edb41464fd3))

## [0.62.0](https://github.com/chio-labs/sqlbuild/compare/v0.61.0...v0.62.0) (2026-08-26)


### Features

* **tests:** add typed SQL test parameterization ([#370](https://github.com/chio-labs/sqlbuild/issues/370)) ([2b0f2d1](https://github.com/chio-labs/sqlbuild/commit/2b0f2d14ab1b21e74b30555175af50111f306e27))

## [0.61.0](https://github.com/chio-labs/sqlbuild/compare/v0.60.0...v0.61.0) (2026-08-26)


### Features

* **kata:** add SQL test policy rules ([#368](https://github.com/chio-labs/sqlbuild/issues/368)) ([9379152](https://github.com/chio-labs/sqlbuild/commit/9379152bd38ae4dfe0f7eabaebb2387e51906922))

## [0.60.0](https://github.com/chio-labs/sqlbuild/compare/v0.59.0...v0.60.0) (2026-08-26)


### Features

* **scopes:** add compiler-enforced declaration scopes ([#366](https://github.com/chio-labs/sqlbuild/issues/366)) ([3bcd274](https://github.com/chio-labs/sqlbuild/commit/3bcd274ccdda48d366ce4ea18eb1d3abbf670315))

## [0.59.0](https://github.com/chio-labs/sqlbuild/compare/v0.58.0...v0.59.0) (2026-08-26)


### Features

* **constants:** support typed SQL values ([#364](https://github.com/chio-labs/sqlbuild/issues/364)) ([530231d](https://github.com/chio-labs/sqlbuild/commit/530231df3ec731f72a0d0cad7395b07d52f140be))

## [0.58.0](https://github.com/chio-labs/sqlbuild/compare/v0.57.0...v0.58.0) (2026-08-26)


### Features

* **sql:** unify native resource headers ([#362](https://github.com/chio-labs/sqlbuild/issues/362)) ([fbeafab](https://github.com/chio-labs/sqlbuild/commit/fbeafabb57e02a25a4da4c3771928a7191e806d6))

## [0.57.0](https://github.com/chio-labs/sqlbuild/compare/v0.56.2...v0.57.0) (2026-08-26)


### Features

* **kata:** complete native policy verification ([#360](https://github.com/chio-labs/sqlbuild/issues/360)) ([cdd74c6](https://github.com/chio-labs/sqlbuild/commit/cdd74c6a9bff283093e1ed0df63491353779af25))

## [0.56.2](https://github.com/chio-labs/sqlbuild/compare/v0.56.1...v0.56.2) (2026-08-26)


### Bug Fixes

* simplify SQL hook validation ([#358](https://github.com/chio-labs/sqlbuild/issues/358)) ([7222e59](https://github.com/chio-labs/sqlbuild/commit/7222e5954753d9c83327a339dcb1661dc6977ab7))

## [0.56.1](https://github.com/chio-labs/sqlbuild/compare/v0.56.0...v0.56.1) (2026-08-25)


### Documentation

* support navigation root pages ([#356](https://github.com/chio-labs/sqlbuild/issues/356)) ([021fa1f](https://github.com/chio-labs/sqlbuild/commit/021fa1ffccd6c17ce2b9eddd9a6fc8cefe83b322))

## [0.56.0](https://github.com/chio-labs/sqlbuild/compare/v0.55.9...v0.56.0) (2026-08-25)


### Features

* add first-class SQL hook resources ([#354](https://github.com/chio-labs/sqlbuild/issues/354)) ([499a083](https://github.com/chio-labs/sqlbuild/commit/499a0838024341e6d1d535a3d3b5b77dc6d02cef))

## [0.55.9](https://github.com/chio-labs/sqlbuild/compare/v0.55.8...v0.55.9) (2026-08-25)


### Documentation

* clarify standalone and dbt positioning ([#351](https://github.com/chio-labs/sqlbuild/issues/351)) ([68e3d68](https://github.com/chio-labs/sqlbuild/commit/68e3d68cbeed6048ba23d4e6cb4458e1ebe2dacb))

## [0.55.8](https://github.com/chio-labs/sqlbuild/compare/v0.55.7...v0.55.8) (2026-08-25)


### Performance Improvements

* **cli:** lazy-load command handlers ([#347](https://github.com/chio-labs/sqlbuild/issues/347)) ([77b1b1d](https://github.com/chio-labs/sqlbuild/commit/77b1b1d6744eda784e6cbd58fc857d009c7a1894))

## [0.55.7](https://github.com/chio-labs/sqlbuild/compare/v0.55.6...v0.55.7) (2026-08-25)


### Performance Improvements

* **compiler:** reduce warm compile overhead ([#345](https://github.com/chio-labs/sqlbuild/issues/345)) ([360766e](https://github.com/chio-labs/sqlbuild/commit/360766e64d77c22d522d1b71dcd28c623387a2b6))

## [0.55.6](https://github.com/chio-labs/sqlbuild/compare/v0.55.5...v0.55.6) (2026-08-25)


### Performance Improvements

* upgrade Polyglot and increase E2E workers ([#343](https://github.com/chio-labs/sqlbuild/issues/343)) ([30832e9](https://github.com/chio-labs/sqlbuild/commit/30832e9e4eada2f6baf25ea9b903d12f2d707076))

## [0.55.5](https://github.com/chio-labs/sqlbuild/compare/v0.55.4...v0.55.5) (2026-08-25)


### Documentation

* simplify README positioning and CI scope ([#341](https://github.com/chio-labs/sqlbuild/issues/341)) ([7a9b39d](https://github.com/chio-labs/sqlbuild/commit/7a9b39d72a1c4393bb711e603fc6ef9d76670d82))

## [0.55.4](https://github.com/chio-labs/sqlbuild/compare/v0.55.3...v0.55.4) (2026-08-25)


### Performance Improvements

* **compiler:** parallelize cache closure analysis ([#338](https://github.com/chio-labs/sqlbuild/issues/338)) ([64f15f3](https://github.com/chio-labs/sqlbuild/commit/64f15f361e169597f17cd5f4663531b5ece31206))

## [0.55.3](https://github.com/chio-labs/sqlbuild/compare/v0.55.2...v0.55.3) (2026-08-25)


### Performance Improvements

* **compiler:** scope schema cache invalidation ([#336](https://github.com/chio-labs/sqlbuild/issues/336)) ([ac797bf](https://github.com/chio-labs/sqlbuild/commit/ac797bfd9be0ee89e7139d7884b332e9bdfb240f))

## [0.55.2](https://github.com/chio-labs/sqlbuild/compare/v0.55.1...v0.55.2) (2026-08-24)


### Performance Improvements

* **compiler:** complete large-project roadmap ([#334](https://github.com/chio-labs/sqlbuild/issues/334)) ([b482ee9](https://github.com/chio-labs/sqlbuild/commit/b482ee966f3f1556840aa0a8c589306387486147))

## [0.55.1](https://github.com/chio-labs/sqlbuild/compare/v0.55.0...v0.55.1) (2026-08-24)


### Performance Improvements

* **compiler:** scan SQL references linearly ([#329](https://github.com/chio-labs/sqlbuild/issues/329)) ([bd45462](https://github.com/chio-labs/sqlbuild/commit/bd4546227ba100fb3bd6bc5462e175a65889c189))

## [0.55.0](https://github.com/chio-labs/sqlbuild/compare/v0.54.2...v0.55.0) (2026-08-24)


### Features

* add concurrent microbatch recovery ([#326](https://github.com/chio-labs/sqlbuild/issues/326)) ([6092202](https://github.com/chio-labs/sqlbuild/commit/6092202ad9a3b6b001f7e7a3006d2c22d0c17994))
* add Snowflake build cost telemetry ([#325](https://github.com/chio-labs/sqlbuild/issues/325)) ([bf7af06](https://github.com/chio-labs/sqlbuild/commit/bf7af06d9836f774c821fbba0cffefd25d923caf))
* **compiler:** add reusable model schemas ([#323](https://github.com/chio-labs/sqlbuild/issues/323)) ([9e9bd48](https://github.com/chio-labs/sqlbuild/commit/9e9bd4831e4b41aa6f9a6c49ce21d626fdcaf45f))
* support managed table functions and cursor bounds ([#322](https://github.com/chio-labs/sqlbuild/issues/322)) ([49915f9](https://github.com/chio-labs/sqlbuild/commit/49915f9e593d0cb70c8b3c84967f4340b0600f9a))


### Bug Fixes

* **cli:** support interactive connection authentication ([#328](https://github.com/chio-labs/sqlbuild/issues/328)) ([dd30532](https://github.com/chio-labs/sqlbuild/commit/dd3053266468dde063828672b5566ed38fd6bfd3))
* **compiler:** deduplicate model schema audits ([#324](https://github.com/chio-labs/sqlbuild/issues/324)) ([41414d4](https://github.com/chio-labs/sqlbuild/commit/41414d4ffd4bc503ddaff3938f8a76d06b151fa0))
* **compiler:** preserve custom cast type names ([#327](https://github.com/chio-labs/sqlbuild/issues/327)) ([bbbe62d](https://github.com/chio-labs/sqlbuild/commit/bbbe62d78cd5e0656dee70907fa86b9147b5d237))
* **release:** use delivery app for release PRs ([#332](https://github.com/chio-labs/sqlbuild/issues/332)) ([f2d7956](https://github.com/chio-labs/sqlbuild/commit/f2d79562c54d15769c1a86936fbe2273ff54c8be))
* **virtual:** serialize microbatch state operations ([#330](https://github.com/chio-labs/sqlbuild/issues/330)) ([4f14b39](https://github.com/chio-labs/sqlbuild/commit/4f14b3971b43347ae020ae43b540ee8d65eb8df8))

## [0.54.2](https://github.com/chio-labs/sqlbuild/compare/v0.54.1...v0.54.2) (2026-08-23)


### Bug Fixes

* **kata:** enable standard policy and tighten enums ([#320](https://github.com/chio-labs/sqlbuild/issues/320)) ([076e041](https://github.com/chio-labs/sqlbuild/commit/076e0410da88ae207ead9ba303f5a61d360be098))

## [0.54.1](https://github.com/chio-labs/sqlbuild/compare/v0.54.0...v0.54.1) (2026-08-23)


### Bug Fixes

* include license in source distributions ([#318](https://github.com/chio-labs/sqlbuild/issues/318)) ([fbf84bb](https://github.com/chio-labs/sqlbuild/commit/fbf84bb695308e721cb11e803dc37cfe1ba1b89c))

## [0.54.0](https://github.com/chio-labs/sqlbuild/compare/v0.53.0...v0.54.0) (2026-08-23)


### Features

* add kata SQL architecture checks ([#314](https://github.com/chio-labs/sqlbuild/issues/314)) ([0bdb16e](https://github.com/chio-labs/sqlbuild/commit/0bdb16efade964374adc7d1a9537c00d21544f2b))

## [0.53.0](https://github.com/chio-labs/sqlbuild/compare/v0.52.0...v0.53.0) (2026-08-22)


### Features

* **incremental:** guard selective merge state ([#315](https://github.com/chio-labs/sqlbuild/issues/315)) ([9126551](https://github.com/chio-labs/sqlbuild/commit/9126551293221d88b290c9dfc46f9e46aac573b2))

## [0.52.0](https://github.com/chio-labs/sqlbuild/compare/v0.51.0...v0.52.0) (2026-08-21)


### Features

* **compiler:** add expansion span models and offset mapping ([9bfbd7b](https://github.com/chio-labs/sqlbuild/commit/9bfbd7b09e986de42b3a0b1dfd29890a58d0e3dc))
* **compiler:** emit substitution spans from every expansion pass ([1ce9d32](https://github.com/chio-labs/sqlbuild/commit/1ce9d322faf17542fc72c938d78c2851d7f8f25b))
* **lint:** add sqb lint and sqb format with sqruff and native header rules ([c4e47cd](https://github.com/chio-labs/sqlbuild/commit/c4e47cda9b1e6f6a49eb66be03437633710cb615))
* **lint:** lint the SQL the project actually produces ([1833273](https://github.com/chio-labs/sqlbuild/commit/18332735d5825a29c3f23e14c442bff9f7f2568f))
* **lint:** neutralize sqlbuild interpolation with unique sentinels ([e99a4be](https://github.com/chio-labs/sqlbuild/commit/e99a4befbc8e32671d4857f5eccba68d1d3d4bf0))
* **lint:** reject unsupported sqruff dialects instead of linting silently ([a09157b](https://github.com/chio-labs/sqlbuild/commit/a09157b570aa4978083be85df866f524b60d0ca2))
* **lint:** translate adapter dialect and scaffold .sqruff on lint/format ([504c425](https://github.com/chio-labs/sqlbuild/commit/504c425c630cda1f7e946f86984a535c9fe464a1))


### Bug Fixes

* **lint:** handle scoped declarations and formatting edge cases ([f367ed9](https://github.com/chio-labs/sqlbuild/commit/f367ed98cde77652250a7962af6376c68ba231dc))
* **lint:** satisfy policy checks for formatting fixes ([76cc7cd](https://github.com/chio-labs/sqlbuild/commit/76cc7cd3269fe9eed3751c51a6ed6c36162f9559))
* **plan:** render all model change diffs ([f57ac80](https://github.com/chio-labs/sqlbuild/commit/f57ac80d8fe210ae0fa4b0af5ab676ae26adc97c))
* **plan:** render all model change diffs ([b8ae726](https://github.com/chio-labs/sqlbuild/commit/b8ae726b259005bdbcdb80ddb70ca72a0f2e68bf))

## [0.51.0](https://github.com/chio-labs/sqlbuild/compare/v0.50.0...v0.51.0) (2026-08-18)


### Features

* **compiler:** add enum and constant declarations ([9100727](https://github.com/chio-labs/sqlbuild/commit/91007278a55f3a588e04ff0f4401c184bf0e68b7))


### Bug Fixes

* **ci:** keep release lockfile synchronized ([55bba3b](https://github.com/chio-labs/sqlbuild/commit/55bba3bc6ac8a33ee921cdc75f355b68de889264))

## [0.50.0](https://github.com/chio-labs/sqlbuild/compare/v0.49.0...v0.50.0) (2026-08-18)


### Features

* **cli:** adopt balanced color hierarchy for human output ([eac4ddc](https://github.com/chio-labs/sqlbuild/commit/eac4ddc9842a670038a1f57c9821fb6ab92d8fe4))
* **cli:** clarify virtual state and expand previews ([3b94316](https://github.com/chio-labs/sqlbuild/commit/3b943167e06784f8cc174b92ef71ef489b2f67ee))
* **cli:** dim kind columns, accent change actions, fix spinner wrap and error-label padding ([b17b1ef](https://github.com/chio-labs/sqlbuild/commit/b17b1efc31f98fa77c0596707a282373dff95025))
* **cli:** refine hierarchy and add output previews ([7607c4f](https://github.com/chio-labs/sqlbuild/commit/7607c4f08636a00d525fdc406a7b65e4939d8804))
* **cli:** structural output hierarchy across SQLBuild CLI ([7c46d43](https://github.com/chio-labs/sqlbuild/commit/7c46d43174f1e61238e919a4201e37e699b63d80))
* **cli:** structure source freshness output ([c0e42f4](https://github.com/chio-labs/sqlbuild/commit/c0e42f4ef110995d985b9b32e559ae154b657ae7))
* **cli:** structured build surface - phase lines, status cells, dim timings ([e321e11](https://github.com/chio-labs/sqlbuild/commit/e321e11232e414fc9d954c61c23cafd59da5a1d2))
* **cli:** structured clone completion and connection phase lines ([e5a154d](https://github.com/chio-labs/sqlbuild/commit/e5a154d711125854449c8e309eaee285bbb7e7a5))
* **cli:** structured dbt plan, compile, lineage, promote, rollback surfaces ([7c9e51a](https://github.com/chio-labs/sqlbuild/commit/7c9e51aa1f9d4cb9bf0e8e69ac22b11318d038e8))
* **cli:** structured load, seed, test surfaces and e2e/integration expectations ([16667c5](https://github.com/chio-labs/sqlbuild/commit/16667c547bc756a5e42509828ed3287d74f30eff))
* **cli:** structured plan surface - tree entries, dim leaf details, warnings tree ([ded8df1](https://github.com/chio-labs/sqlbuild/commit/ded8df1b4f7a0dc92eb001cefba3b1f23ead9910))
* **cli:** surface failing tests inline and roll up skipped nodes in the build footer ([0be7a8e](https://github.com/chio-labs/sqlbuild/commit/0be7a8e9a6f8cc2801866e71f67bcb9c0cad71c0))


### Bug Fixes

* repair mangled f-string in virtual build state e2e ([90fed70](https://github.com/chio-labs/sqlbuild/commit/90fed70e95943fd0d5f1ddef99462e6d00408a10))


### Documentation

* **readme:** drop stale dbt clone/diff and standard changes-only references ([e2455cd](https://github.com/chio-labs/sqlbuild/commit/e2455cddb58554a8cb1bbde7366e05258af808d5))
* rename chained unit tests to multi-model tests ([89a6bd6](https://github.com/chio-labs/sqlbuild/commit/89a6bd665f4c9feaaff670beb5311a52d249e226))

## [0.49.0](https://github.com/chio-labs/sqlbuild/compare/v0.48.7...v0.49.0) (2026-08-16)


### Features

* **build:** add per-batch spinner timing and mutation-proof tests ([6ad998e](https://github.com/chio-labs/sqlbuild/commit/6ad998ebed037b981f16cec15a977e7d086bcc1b))
* **build:** render whole-day cursor bounds as dates in progress and summaries ([326d0ed](https://github.com/chio-labs/sqlbuild/commit/326d0ed2b3ddde6c499fc0ffa490c54252475a26))
* **build:** report microbatch batch count and cursor range ([ced59ed](https://github.com/chio-labs/sqlbuild/commit/ced59ed1b389ab0bfdf41be213dad8117fc38878))
* **build:** show live batch counter on the active row and batch size in the summary ([8cc8916](https://github.com/chio-labs/sqlbuild/commit/8cc8916363abc3636ad01d29bf217d42cc09a078))
* **build:** stream per-batch progress and batch summary during execution ([d9f790a](https://github.com/chio-labs/sqlbuild/commit/d9f790a23af53e8d6a259f18ab2b7ab404270550))
* **build:** surface row counts from adapter DML through microbatch output ([6e7697c](https://github.com/chio-labs/sqlbuild/commit/6e7697cb6bb00478904a395e0210fb55b736860a))
* **plan:** expose effective microbatch cursor work ([ddd421e](https://github.com/chio-labs/sqlbuild/commit/ddd421ee2e835eb30cd5111adf005f66614c8d1c))


### Bug Fixes

* **ci:** repair full verification failures ([8ce2fd3](https://github.com/chio-labs/sqlbuild/commit/8ce2fd3ec574ed2a4358c4c5510f057e8e3f8cef))
* **cli:** stop truncating batch progress in spinner line ([ca493d7](https://github.com/chio-labs/sqlbuild/commit/ca493d744da853b67dc1816887897ebd10a48dc6))
* **cursor:** honour --start/--end-cursor-ts for model-backed cursor inputs ([e70c044](https://github.com/chio-labs/sqlbuild/commit/e70c0443ccdd13fd458a5c39f313f45a2baf3826))
* **cursor:** resolve branch review findings ([c4a66d4](https://github.com/chio-labs/sqlbuild/commit/c4a66d4d744f09aa4f0b7d0c13cc6b6e1e59f236))
* **cursors:** include the final cursor value for date and decimal bounds ([889c267](https://github.com/chio-labs/sqlbuild/commit/889c267a56a807614791f90aa4c4ecd5e024948a))
* **cursors:** treat operator --end-cursor-ts as inclusive via one canonical step ([7096596](https://github.com/chio-labs/sqlbuild/commit/709659671489597d3896e67698df014b6b3ef68d))
* **plan:** make the query-changed warning consequence-first and actionable ([b373d2a](https://github.com/chio-labs/sqlbuild/commit/b373d2abb4a9f67cf318239438feb00b0e9c22eb))
* **planner:** compare warehouse state schemas case-insensitively ([7eae7f1](https://github.com/chio-labs/sqlbuild/commit/7eae7f12ddf621b7d2c41cc654fba4af24168d52))
* **plan:** show the resolved inclusive cursor range for microbatch models ([861b976](https://github.com/chio-labs/sqlbuild/commit/861b97636bf0c4781c6d9d8326bd55696270ba4c))

## [0.48.7](https://github.com/chio-labs/sqlbuild/compare/v0.48.6...v0.48.7) (2026-08-02)


### Bug Fixes

* **loaders:** isolate schemas and clone managed sources ([253cd2b](https://github.com/chio-labs/sqlbuild/commit/253cd2b44732cc34adf6e753bf0746f3d8f648b9))
* **loaders:** isolate schemas and clone managed sources ([3003167](https://github.com/chio-labs/sqlbuild/commit/300316787a6bf5678a942a5534f986c0c7cbf7d1))


### Documentation

* surface local configuration workflow ([ae7cdd7](https://github.com/chio-labs/sqlbuild/commit/ae7cdd703c4d6329c8697ec6da4a95fc4bebe007))

## [0.48.6](https://github.com/chio-labs/sqlbuild/compare/v0.48.5...v0.48.6) (2026-08-02)


### Bug Fixes

* **cli:** complete query and SQL Server diff parity ([29b131a](https://github.com/chio-labs/sqlbuild/commit/29b131ac55785ee6b4b1e4da18ed525dc46a4bda))
* **cli:** complete query and SQL Server diff parity ([1084a1e](https://github.com/chio-labs/sqlbuild/commit/1084a1e05708e0b0f626dcd9177cfe7160a9d330))

## [0.48.5](https://github.com/chio-labs/sqlbuild/compare/v0.48.4...v0.48.5) (2026-08-01)


### Bug Fixes

* **cli:** scope freshness diagnostics to changes-only ([dc7f043](https://github.com/chio-labs/sqlbuild/commit/dc7f043609dbc883236d1a453e1773095a35c75b))
* **cli:** scope freshness diagnostics to changes-only ([07bd489](https://github.com/chio-labs/sqlbuild/commit/07bd489c1bc4f79d549c8448b680eba2abebf959))

## [0.48.4](https://github.com/chio-labs/sqlbuild/compare/v0.48.3...v0.48.4) (2026-08-01)


### Bug Fixes

* **sqlserver:** type loader cursor delete bounds ([79c2213](https://github.com/chio-labs/sqlbuild/commit/79c221364f83612f3cdd512e4fe9852e1f4d01f8))
* **sqlserver:** type loader cursor delete bounds ([7a53481](https://github.com/chio-labs/sqlbuild/commit/7a534813859723e331214476a00c6c38fce0b7f4))

## [0.48.3](https://github.com/chio-labs/sqlbuild/compare/v0.48.2...v0.48.3) (2026-08-01)


### Bug Fixes

* **sqlserver:** harden test SQL and cursor bounds ([d73edbf](https://github.com/chio-labs/sqlbuild/commit/d73edbf77d1c8239fd6d300c7b5fb9c24ef4e0b5))
* **sqlserver:** harden test SQL and cursor bounds ([8e5fb24](https://github.com/chio-labs/sqlbuild/commit/8e5fb24bbadac12d67ccd833920b707e22243c0d))

## [0.48.2](https://github.com/chio-labs/sqlbuild/compare/v0.48.1...v0.48.2) (2026-07-31)


### Bug Fixes

* preserve build errors and normalize schema types ([4753e41](https://github.com/chio-labs/sqlbuild/commit/4753e418fd0add3161435727321902d9ed051f88))
* preserve build errors and normalize schema types ([3480cd1](https://github.com/chio-labs/sqlbuild/commit/3480cd168887c3c1b2e2abd0a821fba53f823768))

## [0.48.1](https://github.com/chio-labs/sqlbuild/compare/v0.48.0...v0.48.1) (2026-07-30)


### Bug Fixes

* **dbt:** simplify interop planning and test accounting ([320e908](https://github.com/chio-labs/sqlbuild/commit/320e9081eb3da0b22dc0cb1e7d3e2da24b5ade35))
* **dbt:** simplify interop planning and test accounting ([2f87b66](https://github.com/chio-labs/sqlbuild/commit/2f87b666c6372279dc3c54ed3afcf0b3c5360e87))

## [0.48.0](https://github.com/chio-labs/sqlbuild/compare/v0.47.0...v0.48.0) (2026-07-23)


### Features

* add dupscore duplication-risk advisory tool ([4b791de](https://github.com/chio-labs/sqlbuild/commit/4b791dea48f445fa4b05bcbb5d48a4001b834052))


### Bug Fixes

* converge virtual planning and lifecycle identity ([867fab7](https://github.com/chio-labs/sqlbuild/commit/867fab7c105efaf95dc17ac63d279f2c94a5840b))
* resolve current physical seeds in virtual plan buildability ([c3f7256](https://github.com/chio-labs/sqlbuild/commit/c3f72569a5b7acc88c442836e42642cbb0bf2b28))

## [0.47.0](https://github.com/chio-labs/sqlbuild/compare/v0.46.1...v0.47.0) (2026-07-17)


### Features

* add SQLBuild Strata policies ([d097d33](https://github.com/chio-labs/sqlbuild/commit/d097d33c46b28a090acd489edee9c1450a9c8e8d))


### Bug Fixes

* make changes-only execution opt-in ([945570c](https://github.com/chio-labs/sqlbuild/commit/945570c189d34118dbaf0101ac54987a641c3660))
* make changes-only execution opt-in ([4ffa692](https://github.com/chio-labs/sqlbuild/commit/4ffa692e82a2de6a81949ef22e8b5fb42ac8949a))
* restore public positional API compatibility ([6c47496](https://github.com/chio-labs/sqlbuild/commit/6c4749609e5fdef3d7927393230cbe700cd980d4))
* update playground adapter contract import ([28712b4](https://github.com/chio-labs/sqlbuild/commit/28712b48c2e22854a96fca6c73e403c0ba993f46))


### Performance Improvements

* make custom Strata rules cacheable ([0140242](https://github.com/chio-labs/sqlbuild/commit/01402429008d5cb51e96aeff717652bfa81623c2))
* make custom Strata rules cacheable ([a17bb55](https://github.com/chio-labs/sqlbuild/commit/a17bb5555239b8e4ee0245e5d2c99e3bd8408736))

## [0.46.1](https://github.com/chio-labs/sqlbuild/compare/v0.46.0...v0.46.1) (2026-07-04)


### Bug Fixes

* align dbt selection staleness warnings ([bc9e73b](https://github.com/chio-labs/sqlbuild/commit/bc9e73b12ba8c091c9611dec449b51ab5f438f09))

## [0.46.0](https://github.com/chio-labs/sqlbuild/compare/v0.45.5...v0.46.0) (2026-07-02)


### Features

* add node source watermark state ([aaac057](https://github.com/chio-labs/sqlbuild/commit/aaac0577bc3255648ab6ddba3b9deab3c9968305))
* add watermark frontier resolution ([554294a](https://github.com/chio-labs/sqlbuild/commit/554294aa6b6483ff46c8b5207cec2cb2d0bc8727))
* complete watermark stale input handling ([5ca0e56](https://github.com/chio-labs/sqlbuild/commit/5ca0e56ba0ffabe366dbf18bf7830d309e6c57b5))
* warn on stale node source watermarks ([8afb164](https://github.com/chio-labs/sqlbuild/commit/8afb16470375108e9d3cf4de7f7c7a289fe2c310))
* wire dbt node source watermarks ([763b0e6](https://github.com/chio-labs/sqlbuild/commit/763b0e6cee741555791dc05f185b3ca53e36945e))
* wire native node source watermarks ([380eac9](https://github.com/chio-labs/sqlbuild/commit/380eac93f6ef7dd1231794fc3350b0c1165a3741))


### Bug Fixes

* batch dbt lineage schema inspection ([8f44588](https://github.com/chio-labs/sqlbuild/commit/8f445883620990f94dbfaba7cbc64ecfb9f0a271))
* refresh dbt prephase status output ([59a842b](https://github.com/chio-labs/sqlbuild/commit/59a842b96987a142b1e050a4684206544365147f))
* refresh dbt prephase status output ([42a142b](https://github.com/chio-labs/sqlbuild/commit/42a142b43dfc3bbcb4a6e8966ba5cef02f2d40de))

## [0.45.5](https://github.com/chio-labs/sqlbuild/compare/v0.45.4...v0.45.5) (2026-06-28)


### Bug Fixes

* polish defer clone prephase output ([f533d1f](https://github.com/chio-labs/sqlbuild/commit/f533d1f578c06ab7e2b90936a993d2a9d0bf1e30))
* polish defer clone prephase output ([97436cb](https://github.com/chio-labs/sqlbuild/commit/97436cbb57ac9b5e64982fc5d4172d593b15e843))

## [0.45.4](https://github.com/chio-labs/sqlbuild/compare/v0.45.3...v0.45.4) (2026-06-28)


### Bug Fixes

* clean defer clone prephase output ([dc50d2d](https://github.com/chio-labs/sqlbuild/commit/dc50d2dcf9e1f24e31e962b5087152dc8e63e0f7))
* clean defer clone prephase output ([16acf85](https://github.com/chio-labs/sqlbuild/commit/16acf856cc1c33b1456cee5fc06322719b05d28e))

## [0.45.3](https://github.com/chio-labs/sqlbuild/compare/v0.45.2...v0.45.3) (2026-06-28)


### Bug Fixes

* stream defer clone prephase progress ([bb2956f](https://github.com/chio-labs/sqlbuild/commit/bb2956f99bd742c7bcc80120c32e4d3daaa4684c))
* stream defer clone prephase progress ([f3c1398](https://github.com/chio-labs/sqlbuild/commit/f3c139803c6b1a6d58d14fe9bfac0b851aa0cbc7))

## [0.45.2](https://github.com/chio-labs/sqlbuild/compare/v0.45.1...v0.45.2) (2026-06-28)


### Bug Fixes

* **dbt:** isolate defer clone prephase output ([9806c24](https://github.com/chio-labs/sqlbuild/commit/9806c24e4dfac3362b78e42dffc5af61248a8912))
* **dbt:** isolate defer clone prephase output ([4a6e9ff](https://github.com/chio-labs/sqlbuild/commit/4a6e9ff60393de9904b62bef5c6fae3880216456))

## [0.45.1](https://github.com/chio-labs/sqlbuild/compare/v0.45.0...v0.45.1) (2026-06-28)


### Bug Fixes

* **dbt:** defer clone pure dbt selections ([299fc98](https://github.com/chio-labs/sqlbuild/commit/299fc98c38782844ca4574068e87c3857717bfc6))
* **dbt:** defer clone pure dbt selections ([978bbdd](https://github.com/chio-labs/sqlbuild/commit/978bbdd36dd8f91a2de8549fb7b8dbd0cb7929ed))

## [0.45.0](https://github.com/chio-labs/sqlbuild/compare/v0.44.4...v0.45.0) (2026-06-28)


### Features

* configure defer clone from project config ([6242def](https://github.com/chio-labs/sqlbuild/commit/6242def3f72b6d14bae98bd680143793ce71aa94))


### Performance Improvements

* optimize source freshness metadata planning ([ac737bf](https://github.com/chio-labs/sqlbuild/commit/ac737bf3f9135668260107d4819172643031c8f0))

## [0.44.4](https://github.com/chio-labs/sqlbuild/compare/v0.44.3...v0.44.4) (2026-06-28)


### Bug Fixes

* **dbt:** order clone views after dependencies ([e135b50](https://github.com/chio-labs/sqlbuild/commit/e135b5004752d3ad8926abb357a1035566b63f7e))
* **dbt:** order clone views after dependencies ([f201639](https://github.com/chio-labs/sqlbuild/commit/f201639edf3a2cc9b74d2144446ae5965387b76a))

## [0.44.3](https://github.com/chio-labs/sqlbuild/compare/v0.44.2...v0.44.3) (2026-06-28)


### Bug Fixes

* **dbt:** align clone output with native clone ([7aecc9e](https://github.com/chio-labs/sqlbuild/commit/7aecc9ec3572754bdd2c08c379bd4b54b5fb616e))
* **dbt:** align clone output with native clone ([43f50c2](https://github.com/chio-labs/sqlbuild/commit/43f50c25ae307a02db89cd7771d2acdc7a47f78b))

## [0.44.2](https://github.com/chio-labs/sqlbuild/compare/v0.44.1...v0.44.2) (2026-06-28)


### Bug Fixes

* **dbt:** make clone selection fail-safe ([ecf7f81](https://github.com/chio-labs/sqlbuild/commit/ecf7f81c7d1caf4b824459861b621f9b00357945))
* **dbt:** make clone selection fail-safe ([cbbb4fb](https://github.com/chio-labs/sqlbuild/commit/cbbb4fbc6e09cfebfae5c61c13fff9915dd5e41a))

## [0.44.1](https://github.com/chio-labs/sqlbuild/compare/v0.44.0...v0.44.1) (2026-06-28)


### Bug Fixes

* **dbt:** show persistent node start progress ([08bb7e2](https://github.com/chio-labs/sqlbuild/commit/08bb7e2a71efbf5d7d2777594e94e9612e5b4002))
* **dbt:** show persistent node start progress ([ca08eb6](https://github.com/chio-labs/sqlbuild/commit/ca08eb6008dae01580d155234d00be55e623a4e0))

## [0.44.0](https://github.com/chio-labs/sqlbuild/compare/v0.43.0...v0.44.0) (2026-06-28)


### Features

* **dbt:** consolidate native and dbt planning helpers ([d99a437](https://github.com/chio-labs/sqlbuild/commit/d99a437a992861567eb5a7133554f042da35c9f7))
* **structure:** prevent dbt planning drift ([91825b1](https://github.com/chio-labs/sqlbuild/commit/91825b152ec59f15da9dba563b82a450955c63e4))

## [0.43.0](https://github.com/chio-labs/sqlbuild/compare/v0.42.1...v0.43.0) (2026-06-27)


### Features

* **structure:** add SC051 flagging warehouse metadata calls inside loops ([36456c8](https://github.com/chio-labs/sqlbuild/commit/36456c824eba3a0f27fa6bf5f0e398e92dbda188))
* **structure:** make SC051 transitive ([dae144d](https://github.com/chio-labs/sqlbuild/commit/dae144d7736f5b69168e257712d315ef5ec05274))
* **structure:** make SC051 transitive and fix the hidden helper-in-loop N+1s ([ef5de4b](https://github.com/chio-labs/sqlbuild/commit/ef5de4b43ea8145ba3bf5d5d9c7b3f23b4e9a534))


### Performance Improvements

* collapse per-item warehouse metadata lookups into one batched RelationLookup ([f5a75b9](https://github.com/chio-labs/sqlbuild/commit/f5a75b922d7e55cdefb381cf47ade319bc4c772e))

## [0.42.1](https://github.com/chio-labs/sqlbuild/compare/v0.42.0...v0.42.1) (2026-06-26)


### Bug Fixes

* **snowflake:** default tables to transient and mirror origin transient-ness on clone ([61b2146](https://github.com/chio-labs/sqlbuild/commit/61b2146afd1a40223d8acdba8a3a0c6d48ca6df9))

## [0.42.0](https://github.com/chio-labs/sqlbuild/compare/v0.41.3...v0.42.0) (2026-06-26)


### Features

* **clone:** stream per-relation progress for native and dbt clone with shared op core ([9fec3d7](https://github.com/chio-labs/sqlbuild/commit/9fec3d78796b338741e191f4afba8db57d0bf44c))


### Bug Fixes

* **planner:** collapse redundant information_schema prechecks into one relation scan ([64e3834](https://github.com/chio-labs/sqlbuild/commit/64e3834605c1b66e6f29beecf55c422363563610))

## [0.41.3](https://github.com/chio-labs/sqlbuild/compare/v0.41.2...v0.41.3) (2026-06-26)


### Bug Fixes

* **dbt:** resolve seed existence from the bulk relation set instead of per-seed queries ([b7aaefb](https://github.com/chio-labs/sqlbuild/commit/b7aaefb4f79c7c021c9da802e380c517b9511cf1))
* **dbt:** resolve seed existence from the bulk relation set instead of per-seed queries ([7a8639d](https://github.com/chio-labs/sqlbuild/commit/7a8639db6570cc3f07199ef1726f13ea07591907))
* **planner:** restructure stale-upstream warning into a capped bulleted message ([68e8d59](https://github.com/chio-labs/sqlbuild/commit/68e8d591f16789efa69ffb916b515c15dfae899a))
* **planner:** restructure stale-upstream warning into a capped bullets ([ccdeb2d](https://github.com/chio-labs/sqlbuild/commit/ccdeb2d75d1cce3e04f51d66544ae9d76ee58af1))

## [0.41.2](https://github.com/chio-labs/sqlbuild/compare/v0.41.1...v0.41.2) (2026-06-26)


### Bug Fixes

* **dbt:** run independent planning state reads in parallel ([76d60a0](https://github.com/chio-labs/sqlbuild/commit/76d60a0af5585926a40049bef88e51e455e02db0))
* **dbt:** run independent planning state reads in parallel ([d422783](https://github.com/chio-labs/sqlbuild/commit/d422783b5ee7ffec71becb02543ca2fb0aa917fa))

## [0.41.1](https://github.com/chio-labs/sqlbuild/compare/v0.41.0...v0.41.1) (2026-06-26)


### Bug Fixes

* **planner:** memoize write-identity hashes to avoid exponential hang ([df812df](https://github.com/chio-labs/sqlbuild/commit/df812df5762a45bf07d3cdec68ff9c23d5076cdb))
* **planner:** memoize write-identity hashes to avoid exponential hang ([c98f865](https://github.com/chio-labs/sqlbuild/commit/c98f8658df26080c9dc9ee274b165210f922086a))

## [0.41.0](https://github.com/chio-labs/sqlbuild/compare/v0.40.1...v0.41.0) (2026-06-26)


### Features

* **build:** add --defer-clone-from and per-command --target ([237b8b9](https://github.com/chio-labs/sqlbuild/commit/237b8b9650baa43789919801a4bb9198e6b7deab))
* **build:** add --defer-clone-from and per-command --target ([c451b02](https://github.com/chio-labs/sqlbuild/commit/c451b020aedd027f70170c89398736e47259b14f))
* **dbt:** persist a Finalizing dbt run progress line after the event stream ([4b93f42](https://github.com/chio-labs/sqlbuild/commit/4b93f4207f71817f8ff071a68b4b49b687dad529))
* **dbt:** remove dbt reuse-from-production, keep change-aware builds + clone/diff ([fd6243a](https://github.com/chio-labs/sqlbuild/commit/fd6243a390ae853e7226e39ddbec0c3eb2767a9a))
* **dbt:** remove sqb dbt identity-diff (dead dbt reuse preview) ([ba8d19d](https://github.com/chio-labs/sqlbuild/commit/ba8d19d687c469a5298160b17c276261de7dd2f4))
* **dbt:** remove sqb dbt identity-diff (dead dbt reuse preview) ([4eca08e](https://github.com/chio-labs/sqlbuild/commit/4eca08e6eccd1b44ed85655c31835df2ae2800e2))
* **dbt:** render a completion status and PASS/WARN/FAIL/SKIP/TOTAL f… ([d40576b](https://github.com/chio-labs/sqlbuild/commit/d40576b7c353cf59eb36de213753e092156dea11))
* **dbt:** render a completion status and PASS/WARN/FAIL/SKIP/TOTAL footer for dbt build ([b3a2447](https://github.com/chio-labs/sqlbuild/commit/b3a2447c1873e94bf27e7eaaef33d107383c8230))
* **dbt:** report progress during post-build state persistence ([d2d1ba1](https://github.com/chio-labs/sqlbuild/commit/d2d1ba1141cebf8740d54044a0a991fd17c280c3))
* **reuse:** enforce strict native reuse and render source freshness via adapter ([beca26e](https://github.com/chio-labs/sqlbuild/commit/beca26ecf6d6f371629f83e59e5ea783241d8416))


### Bug Fixes

* **dbt:** batch model relation planning checks ([19105d7](https://github.com/chio-labs/sqlbuild/commit/19105d7a6b1146a6b68015d99fad0cb599d83625))
* **dbt:** ensure fingerprint schema exists before writing dbt fingerprints ([5fb28a8](https://github.com/chio-labs/sqlbuild/commit/5fb28a8a7029a8f82761cc085ad858b91e89b49f))
* **dbt:** only run changed seeds when models build ([2f5d3a4](https://github.com/chio-labs/sqlbuild/commit/2f5d3a4de7e1ec8a36e0bd8af02d54c7dde211c3))
* **reuse:** satisfy type and test-convention checks for reuse rework ([7ff2829](https://github.com/chio-labs/sqlbuild/commit/7ff2829f9f0ce6c3e275817223a8435a1bf610f3))
* sync release-please manifest to 0.40.1 after revert ([0be12c6](https://github.com/chio-labs/sqlbuild/commit/0be12c637f28ec462b5cc92b265a07881445b764))
* sync release-please manifest to 0.40.1 after revert ([cfd5bcb](https://github.com/chio-labs/sqlbuild/commit/cfd5bcbe15616315447a594450aea3f7d564785b))
* **virtual:** disable reuse planning in virtual environment plans ([309a17d](https://github.com/chio-labs/sqlbuild/commit/309a17d8b5f6917979dd79a7824926bc1c6d620f))

## [0.39.0](https://github.com/chio-labs/sqlbuild/compare/v0.38.0...v0.39.0) (2026-06-26)


### Features

* align reuse policy across native and dbt ([6ef4b8d](https://github.com/chio-labs/sqlbuild/commit/6ef4b8dd08ddc241cde1aaaaa455ff22c977e655))
* align reuse policy across native and dbt ([d50f9f8](https://github.com/chio-labs/sqlbuild/commit/d50f9f868b7102ff15144b7d896197348f81eb56))
* **build:** add --defer-clone-from and per-command --target ([237b8b9](https://github.com/chio-labs/sqlbuild/commit/237b8b9650baa43789919801a4bb9198e6b7deab))
* **build:** add --defer-clone-from and per-command --target ([c451b02](https://github.com/chio-labs/sqlbuild/commit/c451b020aedd027f70170c89398736e47259b14f))
* **dbt:** add identity diff command ([1d7627e](https://github.com/chio-labs/sqlbuild/commit/1d7627e70561081ec0c58691184dde3b5a731397))
* **dbt:** add identity diff command ([900c155](https://github.com/chio-labs/sqlbuild/commit/900c1555d14364bb1b9b9464bd9bdb099bb0d5ce))
* **dbt:** persist a Finalizing dbt run progress line after the event stream ([4b93f42](https://github.com/chio-labs/sqlbuild/commit/4b93f4207f71817f8ff071a68b4b49b687dad529))
* **dbt:** remove dbt reuse-from-production, keep change-aware builds + clone/diff ([fd6243a](https://github.com/chio-labs/sqlbuild/commit/fd6243a390ae853e7226e39ddbec0c3eb2767a9a))
* **dbt:** remove sqb dbt identity-diff (dead dbt reuse preview) ([ba8d19d](https://github.com/chio-labs/sqlbuild/commit/ba8d19d687c469a5298160b17c276261de7dd2f4))
* **dbt:** remove sqb dbt identity-diff (dead dbt reuse preview) ([4eca08e](https://github.com/chio-labs/sqlbuild/commit/4eca08e6eccd1b44ed85655c31835df2ae2800e2))
* **dbt:** render a completion status and PASS/WARN/FAIL/SKIP/TOTAL f… ([d40576b](https://github.com/chio-labs/sqlbuild/commit/d40576b7c353cf59eb36de213753e092156dea11))
* **dbt:** render a completion status and PASS/WARN/FAIL/SKIP/TOTAL footer for dbt build ([b3a2447](https://github.com/chio-labs/sqlbuild/commit/b3a2447c1873e94bf27e7eaaef33d107383c8230))
* **dbt:** report progress during post-build state persistence ([d2d1ba1](https://github.com/chio-labs/sqlbuild/commit/d2d1ba1141cebf8740d54044a0a991fd17c280c3))
* **reuse:** enforce strict native reuse and render source freshness via adapter ([beca26e](https://github.com/chio-labs/sqlbuild/commit/beca26ecf6d6f371629f83e59e5ea783241d8416))


### Bug Fixes

* **dbt:** align identity diff with reuse identity ([d9bee2c](https://github.com/chio-labs/sqlbuild/commit/d9bee2c88556ae3b9b7f308e6803edac18f8f760))
* **dbt:** align identity diff with reuse identity ([dbf00f7](https://github.com/chio-labs/sqlbuild/commit/dbf00f7e510966f3aeea3b9882215422e78770b8))
* **dbt:** batch model relation planning checks ([19105d7](https://github.com/chio-labs/sqlbuild/commit/19105d7a6b1146a6b68015d99fad0cb599d83625))
* **dbt:** batch model relation planning checks ([ffa4b90](https://github.com/chio-labs/sqlbuild/commit/ffa4b906f94660566b1c54b033031f8dab231c6a))
* **dbt:** batch model relation planning checks ([3d88523](https://github.com/chio-labs/sqlbuild/commit/3d885238efe7f0e71ae5bc60b94a812f823b5f7e))
* **dbt:** bound identity diff rendering ([d9ff0af](https://github.com/chio-labs/sqlbuild/commit/d9ff0afd88d27331fbdd309b467481023c188bf4))
* **dbt:** bound identity diff rendering ([3064094](https://github.com/chio-labs/sqlbuild/commit/306409418dda424fcc4bd011b176430348b75370))
* **dbt:** bound reuse git refresh ([bd40a8c](https://github.com/chio-labs/sqlbuild/commit/bd40a8c6abef5c08e6940391ba146ffc5543d490))
* **dbt:** bound reuse git refresh ([0bbf200](https://github.com/chio-labs/sqlbuild/commit/0bbf2006c70f6248f05f43d2a62d3d3832838539))
* **dbt:** cache reuse manifests ([6562e29](https://github.com/chio-labs/sqlbuild/commit/6562e29841493ffa6476957acfc3f9812e27b5d0))
* **dbt:** cache reuse manifests ([bbe1bc3](https://github.com/chio-labs/sqlbuild/commit/bbe1bc33b63dc91cc69175610775b8631e340a8c))
* **dbt:** ensure fingerprint schema exists before writing dbt fingerprints ([5fb28a8](https://github.com/chio-labs/sqlbuild/commit/5fb28a8a7029a8f82761cc085ad858b91e89b49f))
* **dbt:** improve state and execution progress ([24f1e90](https://github.com/chio-labs/sqlbuild/commit/24f1e90743d2b88faf5d20e2f4ca3d766941f3da))
* **dbt:** improve state and execution progress ([f7a9227](https://github.com/chio-labs/sqlbuild/commit/f7a92279a89fdba31e2ccb5ace57a78b76012068))
* **dbt:** improve target and routing resolution ([8235bc7](https://github.com/chio-labs/sqlbuild/commit/8235bc7f0667fb48a3fee55f4f4a762cedfa7706))
* **dbt:** improve target and routing resolution ([5b03b6c](https://github.com/chio-labs/sqlbuild/commit/5b03b6cc3ee1a0eb22b28481ff7632c3a0ef2d0e))
* **dbt:** only run changed seeds when models build ([2f5d3a4](https://github.com/chio-labs/sqlbuild/commit/2f5d3a4de7e1ec8a36e0bd8af02d54c7dde211c3))
* **dbt:** persist execution progress statuses ([3a521f0](https://github.com/chio-labs/sqlbuild/commit/3a521f042b62c6d285d0694aa9b443cf76dcbd92))
* **dbt:** persist execution progress statuses ([c7cb38e](https://github.com/chio-labs/sqlbuild/commit/c7cb38e31cc9e292a75fe43b2ecd847bb531412c))
* **dbt:** preserve snowflake auth cache ([1ab74d0](https://github.com/chio-labs/sqlbuild/commit/1ab74d07d19a9491c5d52352dcc466a795633de6))
* **dbt:** preserve snowflake auth cache ([e95e18a](https://github.com/chio-labs/sqlbuild/commit/e95e18acfc4aafd488bb71b8b65172f15cbecf29))
* **dbt:** render identity diff as set output ([da80307](https://github.com/chio-labs/sqlbuild/commit/da803079186cf3298a78ebd966b33b35b892f376))
* **dbt:** render identity diff as set output ([227d905](https://github.com/chio-labs/sqlbuild/commit/227d90584868d456696924c7a68b72e82a86d2fe))
* **dbt:** render node starts as running rows ([06a56a0](https://github.com/chio-labs/sqlbuild/commit/06a56a0a5b4f465246a140922bbdaae36c9f80f9))
* **dbt:** render node starts as running rows ([9c52d10](https://github.com/chio-labs/sqlbuild/commit/9c52d108d015402cdb9321504f34650b876811ed))
* **dbt:** report identity diff phases ([c3f56fc](https://github.com/chio-labs/sqlbuild/commit/c3f56fccefec6c3f1a7b1dbba70a3af410c16890))
* **dbt:** report identity diff phases ([1eefdf8](https://github.com/chio-labs/sqlbuild/commit/1eefdf8dc39548915db01b93c33374b4608e9c4c))
* **reuse:** satisfy type and test-convention checks for reuse rework ([7ff2829](https://github.com/chio-labs/sqlbuild/commit/7ff2829f9f0ce6c3e275817223a8435a1bf610f3))
* **virtual:** disable reuse planning in virtual environment plans ([309a17d](https://github.com/chio-labs/sqlbuild/commit/309a17d8b5f6917979dd79a7824926bc1c6d620f))

## [0.38.0](https://github.com/chio-labs/sqlbuild/compare/v0.37.7...v0.38.0) (2026-06-23)


### Features

* **dbt:** add configured force and vars merging ([b8bf236](https://github.com/chio-labs/sqlbuild/commit/b8bf23629c37c1808870b03f45830f0119b72cb1))
* **dbt:** add configured force and vars merging ([fecc042](https://github.com/chio-labs/sqlbuild/commit/fecc04240c3dd9e30fbd718b01add1e61f9f7a78))
* **lineage:** use polyglot for rich column lineage ([e269447](https://github.com/chio-labs/sqlbuild/commit/e269447cfc33d1f195390f4e0632bfa57dbdda7c))
* **lineage:** use polyglot for rich column lineage ([7493ecf](https://github.com/chio-labs/sqlbuild/commit/7493ecf3df3bfd18373c3a9182be801725eb766e))

## [0.37.7](https://github.com/chio-labs/sqlbuild/compare/v0.37.6...v0.37.7) (2026-06-23)


### Bug Fixes

* refresh docs skill and dependency lock ([544171b](https://github.com/chio-labs/sqlbuild/commit/544171b9d01ee298407957da5b2f07709d3893df))
* refresh docs skill and dependency lock ([fb5e52c](https://github.com/chio-labs/sqlbuild/commit/fb5e52c43a887109e2dd85e73917d54b50d0a082))

## [0.37.6](https://github.com/chio-labs/sqlbuild/compare/v0.37.5...v0.37.6) (2026-06-23)


### Bug Fixes

* **dbt:** clarify reuse skip messaging, detect default branch, accept  trailing global flags ([cd3d093](https://github.com/chio-labs/sqlbuild/commit/cd3d093a6b4732d17b01d76b468271f166373139))
* **dbt:** clarify reuse skip messaging, detect default branch, accept trailing global flags ([7d0a3b7](https://github.com/chio-labs/sqlbuild/commit/7d0a3b77a4185bd976628eb7957eb619f7ce6284))

## [0.37.5](https://github.com/chio-labs/sqlbuild/compare/v0.37.4...v0.37.5) (2026-06-23)


### Bug Fixes

* **tests:** align real warehouse targets with current dbt behavior ([e57e857](https://github.com/chio-labs/sqlbuild/commit/e57e8575fcb8248a8f399bf0240b63a6ae5fa1e5))
* **tests:** align real warehouse targets with current dbt behavior ([f9818dc](https://github.com/chio-labs/sqlbuild/commit/f9818dc9d10462f93cafd1c049c5094f749b8dbd))
* **tests:** restore dbt profile prebuild table check ([b5a0812](https://github.com/chio-labs/sqlbuild/commit/b5a08121ca49150279ba00ea89f4cf3a81176b80))
* **tests:** restore dbt profile prebuild table check ([9aad85f](https://github.com/chio-labs/sqlbuild/commit/9aad85f11fc45a6efec8032362c4f5d842908108))
* **tests:** unskip databricks warehouse coverage ([80a37bc](https://github.com/chio-labs/sqlbuild/commit/80a37bc95c91f33dbe1bed10d531b7ab2d1ed914))
* **tests:** unskip databricks warehouse coverage ([8a5b661](https://github.com/chio-labs/sqlbuild/commit/8a5b661a5f1ee0dd8c05cb046546a1b55087fab5))

## [0.37.4](https://github.com/chio-labs/sqlbuild/compare/v0.37.3...v0.37.4) (2026-06-22)


### Bug Fixes

* **dbt:** improve lineage output labels ([d09ee4f](https://github.com/chio-labs/sqlbuild/commit/d09ee4fe938dab41d9f87a3c0a753725d6f921a8))
* **dbt:** normalize supported resource types ([57b67c6](https://github.com/chio-labs/sqlbuild/commit/57b67c6b14e6332af0668f3e81cf33f876061be4))
* **dbt:** stabilize dependency-aware version hashes and required upstream execution ([02df9cb](https://github.com/chio-labs/sqlbuild/commit/02df9cbf39e08c1a5eb5e03245a5a0da11d31a38))

## [0.37.3](https://github.com/chio-labs/sqlbuild/compare/v0.37.2...v0.37.3) (2026-06-22)


### Bug Fixes

* **dbt:** fold independent seed content hash and full config into seed identity ([d11e1a7](https://github.com/chio-labs/sqlbuild/commit/d11e1a7878a2b6ef57d2bb33def14e212b329f7e))
* **dbt:** harden exact selection staleness ([7b3fb12](https://github.com/chio-labs/sqlbuild/commit/7b3fb1272fddf755e54b72321e5a8b1325bee401))
* **dbt:** selection-aware seed change tracking, full-refresh scoping, reuse graceful skip ([fe21783](https://github.com/chio-labs/sqlbuild/commit/fe217837b4ad77704073c122eb34f1c0ba938ee1))
* **planner:** harden selection-aware staleness ([da37882](https://github.com/chio-labs/sqlbuild/commit/da3788281610541f0ce6e111498dd66528b7e36c))
* **planner:** share selection staleness classification ([99c24a5](https://github.com/chio-labs/sqlbuild/commit/99c24a59cb6777f1d2b131d3399c99c2b083fdb9))

## [0.37.2](https://github.com/chio-labs/sqlbuild/compare/v0.37.1...v0.37.2) (2026-06-22)


### Bug Fixes

* **executor:** preflight schemas before concurrent builds ([591401b](https://github.com/chio-labs/sqlbuild/commit/591401b96e40abe7ae838eff458c6ca3046b5123))
* **executor:** preflight schemas before concurrent builds ([58c5cce](https://github.com/chio-labs/sqlbuild/commit/58c5ccefa55f1686bcbd51241bf2d6b6b3f3ac09))

## [0.37.1](https://github.com/chio-labs/sqlbuild/compare/v0.37.0...v0.37.1) (2026-06-21)


### Bug Fixes

* **loaders:** run external loaders before opening warehouse connection ([582b089](https://github.com/chio-labs/sqlbuild/commit/582b08964843636569c1058d72cd49e1f6345496))
* **loaders:** run external loaders before opening warehouse connection ([32710f7](https://github.com/chio-labs/sqlbuild/commit/32710f794f512fef4634696be19c087cf118a7fa))

## [0.37.0](https://github.com/chio-labs/sqlbuild/compare/v0.36.0...v0.37.0) (2026-06-21)


### Features

* **dlt:** cover real warehouse destinations ([0a595b6](https://github.com/chio-labs/sqlbuild/commit/0a595b62c436cbe6b6a6440c7b475b5b3f9a5f4c))
* **dlt:** expose destination settings ([1fa1cd8](https://github.com/chio-labs/sqlbuild/commit/1fa1cd8f272e9c31c1730e3f5a0668b079dba962))
* **dlt:** report live source progress ([de4609b](https://github.com/chio-labs/sqlbuild/commit/de4609bd2d9dcc7d0061fcaedadcdc257ab8e303))
* **integrations:** add declarative dlt sources ([c25d721](https://github.com/chio-labs/sqlbuild/commit/c25d721a57cc5aa83724495cc796d9679a5f9dc9))

## [0.36.0](https://github.com/chio-labs/sqlbuild/compare/v0.35.0...v0.36.0) (2026-06-21)


### Features

* add dbt column lineage ([457af59](https://github.com/chio-labs/sqlbuild/commit/457af59dac5dd2c596ce742eceaa2d31aa1d31cd))
* add dbt mixed lineage ([0a438a4](https://github.com/chio-labs/sqlbuild/commit/0a438a4d5b44b75c5174d66f4c6fad6ac74d85f8))
* add dependency baseline reuse ([6fa023d](https://github.com/chio-labs/sqlbuild/commit/6fa023d600b3e9dfdf69e4b3e7dac35cbc3a08ce))
* **dbt:** add dbt clone command ([dad43fa](https://github.com/chio-labs/sqlbuild/commit/dad43fa41e4a64b0e9968a2ab845fa4310b01ffa))
* **dbt:** add dbt clone command ([9aa8bcc](https://github.com/chio-labs/sqlbuild/commit/9aa8bcc8ad13cc648e81bb993bdc629407947532))
* **dbt:** add dbt reuse playground and fix reuse defects ([190260e](https://github.com/chio-labs/sqlbuild/commit/190260e76efd0f2de73fc7bc25cd4e5da88aa5b1))
* **dbt:** add sqb dbt diff against production reuse ref ([ae9d0db](https://github.com/chio-labs/sqlbuild/commit/ae9d0dbe93b4d1cc78e93c8d3d37d3d35608caa4))
* **dbt:** add sqb dbt scenario capture and test --local replay ([3f0fde1](https://github.com/chio-labs/sqlbuild/commit/3f0fde100114a0af03c49373173b236fef386dee))
* **dbt:** add sqb dbt scenario test for warehouse-direct dbt scenarios ([cfa761e](https://github.com/chio-labs/sqlbuild/commit/cfa761eadb4843c30c002a1352559d21397679cc))
* **dbt:** declare sqb dbt execution flags with -- passthrough ([5a18910](https://github.com/chio-labs/sqlbuild/commit/5a18910dc0b314993cd6523f5f2b06772058154e))
* **dbt:** enforce snapshot and ephemeral chain boundaries in dbt tests ([68e4a3f](https://github.com/chio-labs/sqlbuild/commit/68e4a3fd8e29c799854973d17cb904226d0a4a09))
* **dbt:** make dbt executable configurable via DBT_EXECUTABLE ([70e98f9](https://github.com/chio-labs/sqlbuild/commit/70e98f939da1402cc6e0518a6da6604e4374dda2))
* **dbt:** polish dbt init/auto-init reuse setup and harden plan UX ([4fe1b41](https://github.com/chio-labs/sqlbuild/commit/4fe1b41f8720a54c51827565a08ca24adc47ee6c))
* **dbt:** rich column lineage via SQLGlot, fix CTE and seed lineage ([e3dc014](https://github.com/chio-labs/sqlbuild/commit/e3dc0147e4f47de4ffa9d885a563bdd7f7130354))
* **dbt:** support chained dbt model unit tests with cleaner test output ([346402c](https://github.com/chio-labs/sqlbuild/commit/346402c9cb89839117180537b9eecb882d74977d))
* **dbt:** support SQLBuild source and seed mocks ([8267b41](https://github.com/chio-labs/sqlbuild/commit/8267b41cd63ff96ca7793349a61d8af7540efff3))
* **dbt:** support SQLBuild tests targeting dbt models ([d61f404](https://github.com/chio-labs/sqlbuild/commit/d61f404fbe4a83daba20c9ec780ef7daf9bf2499))
* **dbt:** unify __dbt_ref spelling and extend dbt scenario tests ([3da04ab](https://github.com/chio-labs/sqlbuild/commit/3da04ab1f54418d73cb2b74a01339caffe3403aa))


### Bug Fixes

* **dbt:** capture dbt_ref scenario fixtures for local replay ([15e0aa3](https://github.com/chio-labs/sqlbuild/commit/15e0aa3726ed9a3c55937519425f61c492e81591))
* **dbt:** cascade upstream changes into reuse eligibility ([a0d4056](https://github.com/chio-labs/sqlbuild/commit/a0d4056016c68c9d39cb62e6561f3b44c4db2e70))
* **dbt:** correct reuse change-detection, block guard, lineage scope, test pruning ([ddce3c4](https://github.com/chio-labs/sqlbuild/commit/ddce3c4eba5da59362214695b35c5fe8c9e603ca))
* **dbt:** make dbt interop tests and reuse compatible with the Fusion engine ([e5a6bb7](https://github.com/chio-labs/sqlbuild/commit/e5a6bb7fbfb814a9036880cc9e2df916a274b341))
* **dbt:** show only selected models in dbt plan, not passive upstreams ([4289c2b](https://github.com/chio-labs/sqlbuild/commit/4289c2b48bf587eba99b66ad3e54e5e49f4692cb))
* **dbt:** stabilize runner tests with configured executable ([555af17](https://github.com/chio-labs/sqlbuild/commit/555af1794a522e47b9444a4fdefb7f9330201e03))
* run all verify phases ([9b14147](https://github.com/chio-labs/sqlbuild/commit/9b141470386de276d7063d13f577f2cec41d7874))


### Documentation

* refresh README positioning ([49de44a](https://github.com/chio-labs/sqlbuild/commit/49de44ad531d2969b01c7eb340d55928c29d41e7))

## [0.35.0](https://github.com/chio-labs/sqlbuild/compare/v0.34.0...v0.35.0) (2026-06-17)


### Features

* add dbt outcome overlay ([adf4e65](https://github.com/chio-labs/sqlbuild/commit/adf4e65053bb2b8c3a44241d62cee6556671c026))
* add dbt profile init support ([240e86e](https://github.com/chio-labs/sqlbuild/commit/240e86ed14c5d7551bb0b137885f64b902184611))
* add dbt reuse_from compile foundation ([063ceb8](https://github.com/chio-labs/sqlbuild/commit/063ceb8fe4c2c8508caac50d9b3f5e9682d6b6bd))
* add dbt seeded reuse runtime ([bea0981](https://github.com/chio-labs/sqlbuild/commit/bea09816d3d7c7b672ba330d52ae821d3e9904d2))
* add source freshness age policy ([4bcb816](https://github.com/chio-labs/sqlbuild/commit/4bcb816431b2ddb126bc6e6ed8f4e9ea887abb6f))
* auto-init dbt interop projects ([9ba14b5](https://github.com/chio-labs/sqlbuild/commit/9ba14b59dd69c4e79dd1fca83c2cc944f8987752))
* batch table freshness metadata ([78c4802](https://github.com/chio-labs/sqlbuild/commit/78c4802b69e9c5a0c857ce1004f1301940dafd78))
* block stale source downstreams ([bb45f71](https://github.com/chio-labs/sqlbuild/commit/bb45f718fa7b957f6459029aa90da9812940548d))
* execute dbt complete reuse ([f573ba2](https://github.com/chio-labs/sqlbuild/commit/f573ba2cfb100ecb162a923f20c41a5cc2b4ca35))
* expand dbt profile adapters ([cfbc1aa](https://github.com/chio-labs/sqlbuild/commit/cfbc1aa3546319053ea679b8a88a66bdc5329d25))
* expand dbt reuse coverage ([1138005](https://github.com/chio-labs/sqlbuild/commit/113800589ac513d01fdea31ed4749d7d90f14778))
* persist dbt source freshness state ([5a41763](https://github.com/chio-labs/sqlbuild/commit/5a4176318d12bed6e7ff5429ef36f3c91ab5ae94))
* plan dbt reuse candidates ([a2295d1](https://github.com/chio-labs/sqlbuild/commit/a2295d10d4e10f8b25ac25f19cdd132d71fe6d22))
* prune current dbt models ([640b218](https://github.com/chio-labs/sqlbuild/commit/640b218820bc13a4ca8382707a24a9dacc323628))
* resume dbt complete reuse ([69436c6](https://github.com/chio-labs/sqlbuild/commit/69436c653d0a5ea2e81d0a62fc4e67b1b922a9fb))
* show dbt sql diffs ([b037d44](https://github.com/chio-labs/sqlbuild/commit/b037d44a59b51314544d356b37c9b5f0bac30df1))
* track dbt node state ([64c568a](https://github.com/chio-labs/sqlbuild/commit/64c568ab718e55f91f3b9aa5042b0c4669ded4b9))
* translate dbt source freshness ([2868bf2](https://github.com/chio-labs/sqlbuild/commit/2868bf25bad0730b34be85161c98695049029ef7))


### Bug Fixes

* align hook target context naming ([b55e412](https://github.com/chio-labs/sqlbuild/commit/b55e412f8b8227d087b173cc2f253aeacc8bb3b5))
* ban internal re-export shims ([4cd0ddb](https://github.com/chio-labs/sqlbuild/commit/4cd0ddbde1e9fa2e9ff190c8c475247e64c84a60))
* clarify dbt reuse output ([98fe959](https://github.com/chio-labs/sqlbuild/commit/98fe9592da64cc52f693eb08739c4dd985d696b9))
* polish dbt interop output ([1c9f1e2](https://github.com/chio-labs/sqlbuild/commit/1c9f1e29039f6726e08dd592d85dceb9784b8bbb))
* space dbt-only no-work output ([99adedd](https://github.com/chio-labs/sqlbuild/commit/99adedd54b89ba97394196dcf28e91e681c8148b))
* use exact dbt fqn selectors ([012c3e8](https://github.com/chio-labs/sqlbuild/commit/012c3e8a85a7c32711270a1b3c5b19aaa3f219db))

## [0.34.0](https://github.com/chio-labs/sqlbuild/compare/v0.33.0...v0.34.0) (2026-06-13)


### Features

* expose loader node result context ([337f799](https://github.com/chio-labs/sqlbuild/commit/337f799a5362a1d4622eb34b3e58cc031423feab))
* expose loader node result context ([72e4b25](https://github.com/chio-labs/sqlbuild/commit/72e4b25bd72c50940a0cbc0721402b2b377b67aa))
* split SQL function resource types ([6739f49](https://github.com/chio-labs/sqlbuild/commit/6739f493beb580d3406917a3f8027c8262c3e1ea))
* split SQL function resource types ([41c6572](https://github.com/chio-labs/sqlbuild/commit/41c657267224616e4cee4aa2bb1caa01dd9bde78))
* support lifecycle hook skips ([19b7bee](https://github.com/chio-labs/sqlbuild/commit/19b7bee281184809d89b00309462351080d96d91))


### Bug Fixes

* atomically update VDE current refs ([362345a](https://github.com/chio-labs/sqlbuild/commit/362345a9059d36d0974fc3049c6ea6ccf2060520))
* atomically update VDE current refs ([2648201](https://github.com/chio-labs/sqlbuild/commit/26482018b1908925eb6c5be86a07c6e243bb60f8))
* avoid DuckDB duplicate VDE ref inserts ([a7b07a5](https://github.com/chio-labs/sqlbuild/commit/a7b07a5c321f42b22a868d7da84d5e6751136d64))
* avoid DuckDB duplicate VDE ref inserts ([c28481a](https://github.com/chio-labs/sqlbuild/commit/c28481aff197e10b4d3b65a890063bd0982ce855))
* validate Python hook returns ([aff8d57](https://github.com/chio-labs/sqlbuild/commit/aff8d5747af5e233f92a53e55b3c5e4dc3fb9354))

## [0.33.0](https://github.com/chio-labs/sqlbuild/compare/v0.32.0...v0.33.0) (2026-06-13)


### Features

* persist direct node runtime results ([7b1763e](https://github.com/chio-labs/sqlbuild/commit/7b1763e8fe3753a83042b61006081b2089629c10))
* persist virtual node runtime results ([2d35a6e](https://github.com/chio-labs/sqlbuild/commit/2d35a6eabc781d9358e5713ff251e4397dc92137))


### Bug Fixes

* block VDE models after skipped loaders ([ba26393](https://github.com/chio-labs/sqlbuild/commit/ba2639393d85529a71ebd32e3da0cf724f54e8ad))
* make check selectors check-only ([6e84e60](https://github.com/chio-labs/sqlbuild/commit/6e84e60b81b57d9f10b6517fe2c07c9ebb23a533))
* serialize node result DDL ([3a2187a](https://github.com/chio-labs/sqlbuild/commit/3a2187af9e16f52f56565e5fd20decac45ca2a50))
* validate node results across adapters ([068811f](https://github.com/chio-labs/sqlbuild/commit/068811fecf6869da4fa0c2324c135aca9904b652))

## [0.32.0](https://github.com/chio-labs/sqlbuild/compare/v0.31.0...v0.32.0) (2026-06-12)


### Features

* replace run with build flags ([4f65879](https://github.com/chio-labs/sqlbuild/commit/4f65879e1cf0b8499ded9295b97e184216b3a16f))

## [0.31.0](https://github.com/chio-labs/sqlbuild/compare/v0.30.1...v0.31.0) (2026-06-12)


### Features

* add audit always-run reuse guard ([9197f89](https://github.com/chio-labs/sqlbuild/commit/9197f8988136abd7d13d5e937b81d2a9b1887fd7))
* add audit gate identity hashing ([5729672](https://github.com/chio-labs/sqlbuild/commit/5729672c007ea94252733b7c13864a4d6d92b30d))
* add audit gate reuse proof decisions ([c5c38e6](https://github.com/chio-labs/sqlbuild/commit/c5c38e6032e8a2dfaa9e787a6094770ebb379690))
* add direct plan identity diagnostics ([c58a833](https://github.com/chio-labs/sqlbuild/commit/c58a833f2a3c1111c0cfceabb45686c4dc003015))
* add direct replay-on-change planning ([5a6d8d8](https://github.com/chio-labs/sqlbuild/commit/5a6d8d89b8955f45b8957ac8ad73afd26d9874f2))
* add direct reuse planning decisions ([d3c3202](https://github.com/chio-labs/sqlbuild/commit/d3c32027f6540a9d7c4ea29d05427fb5b0bea4af))
* add direct target reuse config ([83c0deb](https://github.com/chio-labs/sqlbuild/commit/83c0deb6197fe4d6c34768dee8f827367aadcda2))
* add run despite unchanged planning ([5dc3973](https://github.com/chio-labs/sqlbuild/commit/5dc3973e613efb4c88bfe1f12a681091464e4d68))
* add standard relation reuse execution ([7805ffa](https://github.com/chio-labs/sqlbuild/commit/7805ffa459ab39a4cd4c13058ce47a89ee4b2bc9))
* add standard reuse origin plumbing ([6b52ea6](https://github.com/chio-labs/sqlbuild/commit/6b52ea67cdb7c8b79352b29da93c5174b481d12b))
* add virtual seed state refs ([a996052](https://github.com/chio-labs/sqlbuild/commit/a996052e3429da6ff912de0f128e07cdcc0f3362))
* complete virtual seed lifecycle ([d266670](https://github.com/chio-labs/sqlbuild/commit/d2666709dea604baf49f52726ddec38e80794e5c))
* compute python node identities ([2315096](https://github.com/chio-labs/sqlbuild/commit/231509668d3f8f568c89a32cb65106d2d0a4af00))
* enforce hard-copy relation reuse ([6f864dd](https://github.com/chio-labs/sqlbuild/commit/6f864dd592f2e17fc97f2868874e4bc04de9fd73))
* gate expanded polyglot compile analysis ([e806367](https://github.com/chio-labs/sqlbuild/commit/e806367541149d6198f273aef630ce9f350f6803))
* generate structure skill ([c059bcd](https://github.com/chio-labs/sqlbuild/commit/c059bcda7b0c804f873928c57627d15d0bf79a3b))
* harden standard relation reuse coverage ([819f592](https://github.com/chio-labs/sqlbuild/commit/819f5921b127d984941d85a210e86482848ce5a7))
* include seeds in virtual version identity ([d7e555c](https://github.com/chio-labs/sqlbuild/commit/d7e555c6a996448f9a8d7d8de8a1c77003b0b401))
* make change pruning the default ([8daaf63](https://github.com/chio-labs/sqlbuild/commit/8daaf636714de7d311bb848eeb1a246f77d7d7ac))
* make change pruning the default ([425463c](https://github.com/chio-labs/sqlbuild/commit/425463c08bc20e94512bfe5e9d8326077766eddf))
* persist audit gate fingerprint metadata ([7b32376](https://github.com/chio-labs/sqlbuild/commit/7b32376f55add2d7d26d94789e22dd99e908d9e2))
* persist python node identities ([27e47a7](https://github.com/chio-labs/sqlbuild/commit/27e47a7a95b7f1b301d9d48cde1878fa4622caa8))
* physicalize virtual seed artifacts ([d296a18](https://github.com/chio-labs/sqlbuild/commit/d296a18a5fa950d0b4e7405c12f343fcb5e738a2))
* prune direct state history in janitor ([1fb16ad](https://github.com/chio-labs/sqlbuild/commit/1fb16ad5fad8ef51e16956b890b6c2b9114f68b8))
* remove sqlglot runtime dependency ([82d432e](https://github.com/chio-labs/sqlbuild/commit/82d432e97e0632337e563151ca89cf77d60d9bbb))
* reuse origin audit proof for table reuse ([2e611e1](https://github.com/chio-labs/sqlbuild/commit/2e611e14141f01bc0c449853dd30248c0bae4247))
* show compile phase progress ([12c642a](https://github.com/chio-labs/sqlbuild/commit/12c642a59dab3c065634b2e2e8de7f3ba017a4d6))
* snapshot direct reuse source state ([bbf2c58](https://github.com/chio-labs/sqlbuild/commit/bbf2c5833b503171528e8447834026a82da96171))
* store virtual python identities in state ([5c4edeb](https://github.com/chio-labs/sqlbuild/commit/5c4edebb0f75abb43b57e8023b3dd6cae2078c89))
* store virtual python identities in state ([b47a42e](https://github.com/chio-labs/sqlbuild/commit/b47a42e0ef8a475a6a1b1773fd27241ec2a239a7))
* support custom baseline relation reuse ([76282ed](https://github.com/chio-labs/sqlbuild/commit/76282ed4cbf3d4e6dcf1a13fd0a49f9600b9cff5))
* support run despite unchanged in virtual planning ([d6480f0](https://github.com/chio-labs/sqlbuild/commit/d6480f00dca67c2efa882aef72fce9ab8a02e8df))
* support snapshot relation reuse seeding ([efa8c5e](https://github.com/chio-labs/sqlbuild/commit/efa8c5efba2cb64ca0572de9ba97fe83d55d49dd))
* support virtual seed state planning ([08146a5](https://github.com/chio-labs/sqlbuild/commit/08146a5c523d53a0dca5cd5c966db002475b376b))
* track seed changes in standard planning ([538faf8](https://github.com/chio-labs/sqlbuild/commit/538faf8e0a54a13e2470250a7413e523170cf045))
* use compact polyglot query analysis ([7c42dfa](https://github.com/chio-labs/sqlbuild/commit/7c42dfac83a70a90fabf82497dfb68bae7a9ee3e))


### Bug Fixes

* align virtual seed artifact selection ([01e82b2](https://github.com/chio-labs/sqlbuild/commit/01e82b21f069ba4897d230fccaacacfa625cadea))
* harden metadata state handling ([71acc4b](https://github.com/chio-labs/sqlbuild/commit/71acc4b3adab3200179513192c9f3d2d27317970))
* keep required functions in pruned plans ([f082fa7](https://github.com/chio-labs/sqlbuild/commit/f082fa7b5f47213f79135af631e6924e4175b9dd))
* normalize databricks string casts ([261b9a2](https://github.com/chio-labs/sqlbuild/commit/261b9a2d68cccab43d9ee939988036767d5e82e0))
* render scenario relation names through the adapter ([aeb7956](https://github.com/chio-labs/sqlbuild/commit/aeb79565973e5348d88c6fa6e4ba82a13d9c4d0f))
* repair sqlserver virtual test config ([abb6557](https://github.com/chio-labs/sqlbuild/commit/abb65570dcc77d397a37e4d1879855db35a9e6cc))
* replace exception-swallowing existence probes with adapter metadata checks ([c55248d](https://github.com/chio-labs/sqlbuild/commit/c55248d50d4d4a0f360ea8a5c55352e48201093d))
* restore bigquery regression coverage ([05ecaee](https://github.com/chio-labs/sqlbuild/commit/05ecaee8c36ccf6f3fe0eda28565ebf4ed45154a))
* update reuse audit output expectations ([efa5770](https://github.com/chio-labs/sqlbuild/commit/efa5770bdf474e255371424489d55727a7b95a87))


### Performance Improvements

* expand compact sql analysis usage ([a2b30df](https://github.com/chio-labs/sqlbuild/commit/a2b30df23afd62747d6bbf467cf343e66d41a84e))
* read latest direct state in SQL ([616284b](https://github.com/chio-labs/sqlbuild/commit/616284b892fc24d08bc69c88bfbc96fa605ef3cf))


### Documentation

* refresh project readme ([bd92c31](https://github.com/chio-labs/sqlbuild/commit/bd92c3185fe8d705e7089c3e090289cdfe75b2ee))

## [0.30.1](https://github.com/chio-labs/sqlbuild/compare/v0.30.0...v0.30.1) (2026-06-08)


### Bug Fixes

* avoid recursive compile layer counting ([312090f](https://github.com/chio-labs/sqlbuild/commit/312090f894f3284ab2a962f0d8ef3760fe74466d))
* restore compile analysis parity ([f3bdf6e](https://github.com/chio-labs/sqlbuild/commit/f3bdf6ed9495bdc485e97b619232274b609bb25b))


### Performance Improvements

* fuse compact sql analysis ([07982a5](https://github.com/chio-labs/sqlbuild/commit/07982a588e10a76f16a13093e2b4c550894a8dbc))
* parallelize compile sql analysis ([703550f](https://github.com/chio-labs/sqlbuild/commit/703550fe0db48373c0135a840bbb5674dd4c72c3))
* reduce compile discovery overhead ([64375cf](https://github.com/chio-labs/sqlbuild/commit/64375cf8996e0ec52afa197884cfc228a1612442))
* reduce compile scanner overhead ([d4f2d75](https://github.com/chio-labs/sqlbuild/commit/d4f2d750a3a6daaf941dd0bab813e5cc9b187ea2))
* speed up compile analysis ([507b61d](https://github.com/chio-labs/sqlbuild/commit/507b61da545fb30a245d3e2143e23a0a8977f640))
* speed up compile analysis ([e33eedc](https://github.com/chio-labs/sqlbuild/commit/e33eedca6cbb90c6402920168e7f8e4401067a30))

## [0.30.0](https://github.com/chio-labs/sqlbuild/compare/v0.29.0...v0.30.0) (2026-06-07)


### Features

* add provider base API ([595ca69](https://github.com/chio-labs/sqlbuild/commit/595ca694b7f34487986837de60ba624a6322e882))
* add provider runtime sessions ([19518f9](https://github.com/chio-labs/sqlbuild/commit/19518f9f893586cdba1c8f17890391d94a5f6e88))
* discover project providers ([d2b921d](https://github.com/chio-labs/sqlbuild/commit/d2b921d99928d5f1c1f81d05dad8fd7e4bfd1421))
* expose providers on python contexts ([cc86c65](https://github.com/chio-labs/sqlbuild/commit/cc86c65db3569482b886303245e01ce1636dab4f))
* inject providers into python nodes ([a085da5](https://github.com/chio-labs/sqlbuild/commit/a085da51899b4d36bea34b957f6001fac7ebd340))
* show provider usage in plans ([6c06f16](https://github.com/chio-labs/sqlbuild/commit/6c06f16e61a44437335205a40a6dfc9a2ec4277c))
* support providers in python hooks ([ce276da](https://github.com/chio-labs/sqlbuild/commit/ce276daaa9fd1597a4f7315905d595ddae5dd9fb))
* wire providers into command execution ([86f5d05](https://github.com/chio-labs/sqlbuild/commit/86f5d059529424b7ed238b03fb9d9c17aa7f65a6))


### Bug Fixes

* isolate provider discovery imports ([96b6101](https://github.com/chio-labs/sqlbuild/commit/96b61016a3e7e69a66ed7eaaa3227622b70f588c))
* polish provider diagnostics ([4a87c81](https://github.com/chio-labs/sqlbuild/commit/4a87c810aace7719449a88098d91c699a8be00ee))
* preserve provider suffix in default names ([e095507](https://github.com/chio-labs/sqlbuild/commit/e0955070c8c61d357659833ae534173bf8d9972d))

## [0.29.0](https://github.com/chio-labs/sqlbuild/compare/v0.28.1...v0.29.0) (2026-06-06)


### Features

* add typed model lifecycle hooks ([0f92dd2](https://github.com/chio-labs/sqlbuild/commit/0f92dd233c65ef71b28d96b9122c334efe80bba4))
* discover python lifecycle hooks ([692c318](https://github.com/chio-labs/sqlbuild/commit/692c318d9d2530c07dc5b032061d3243b1c11dfe))
* invoke python lifecycle hooks ([9506f9d](https://github.com/chio-labs/sqlbuild/commit/9506f9ddad5b9cd8ea4752608d082e78d2cabb1f))
* scaffold hooks directory on init ([5a773b4](https://github.com/chio-labs/sqlbuild/commit/5a773b4aa86094f6a704323726022cb3caac3013))
* show lifecycle hooks in build output ([75db00b](https://github.com/chio-labs/sqlbuild/commit/75db00bbf574caf37f25571bd3bb4be735095d0b))
* validate python lifecycle hooks ([1b63282](https://github.com/chio-labs/sqlbuild/commit/1b63282a4ddc21c75680bac1e1983dc68f18fca4))

## [0.28.1](https://github.com/chio-labs/sqlbuild/compare/v0.28.0...v0.28.1) (2026-06-06)


### Documentation

* clarify playground quick start ([75fa2c0](https://github.com/chio-labs/sqlbuild/commit/75fa2c0449fd96a241d29689c6d6d0b0b3cdb603))
* clarify playground quick start ([e0da66e](https://github.com/chio-labs/sqlbuild/commit/e0da66ee5203ea94585d1d81a2bb43c78702429c))

## [0.28.0](https://github.com/chio-labs/sqlbuild/compare/v0.27.0...v0.28.0) (2026-06-06)


### Features

* add source freshness command ([a2d543d](https://github.com/chio-labs/sqlbuild/commit/a2d543d4efeab7df472c7d02385c7a75a6fa116f))
* add source freshness state comparison ([77c70d9](https://github.com/chio-labs/sqlbuild/commit/77c70d90310ca399f346a8390089a7b0cf540b55))


### Bug Fixes

* place provider default target at top level ([a861c03](https://github.com/chio-labs/sqlbuild/commit/a861c03cf263db723f16d1ae1f2447805d23a588))

## [0.27.0](https://github.com/chio-labs/sqlbuild/compare/v0.26.2...v0.27.0) (2026-06-03)


### Features

* add bigquery and databricks freshness metadata ([875796d](https://github.com/chio-labs/sqlbuild/commit/875796d1990dda1ec590854a6367d0af4660b85b))
* add source freshness metadata foundation ([60d9d98](https://github.com/chio-labs/sqlbuild/commit/60d9d98a5ce90024014b7fbf13d06e3bd9fddb41))
* enforce virtual source freshness skips ([278e753](https://github.com/chio-labs/sqlbuild/commit/278e75351fe3f262b52e66448016f4846ca622ed))
* harden virtual execution signatures ([75c4dc3](https://github.com/chio-labs/sqlbuild/commit/75c4dc354aa84520009c1f3a7e67db9b0f864d80))
* include source freshness in virtual hashes ([952a18e](https://github.com/chio-labs/sqlbuild/commit/952a18e9bd3cd8c153232a707e811d59f2e7411f))
* persist virtual source freshness observations ([9bd6380](https://github.com/chio-labs/sqlbuild/commit/9bd6380f7cb0570da9e2d8045d90889d9a646252))


### Bug Fixes

* run read-side check dependencies ([6e4e8f8](https://github.com/chio-labs/sqlbuild/commit/6e4e8f8a2ec92c284ed77709325550420397d219))

## [0.26.2](https://github.com/chio-labs/sqlbuild/compare/v0.26.1...v0.26.2) (2026-06-03)


### Bug Fixes

* harden soft and hard skip semantics ([f7459d3](https://github.com/chio-labs/sqlbuild/commit/f7459d3294d164eaf2044dec6eb6e52bd5a9e4c2))
* harden soft and hard skip semantics ([22db952](https://github.com/chio-labs/sqlbuild/commit/22db952587b41f1f7e2e4933cf02482088458d4f))

## [0.26.1](https://github.com/chio-labs/sqlbuild/compare/v0.26.0...v0.26.1) (2026-06-02)


### Bug Fixes

* enforce python node factory folders ([ec2b7ac](https://github.com/chio-labs/sqlbuild/commit/ec2b7acf3e0eea237f209b394f9db1c4994fc602))
* enforce python node factory folders ([27117d6](https://github.com/chio-labs/sqlbuild/commit/27117d69e83dd5e63e73f796d5f02bf462796fcf))

## [0.26.0](https://github.com/chio-labs/sqlbuild/compare/v0.25.1...v0.26.0) (2026-06-02)


### Features

* add python node factories ([ba64a5d](https://github.com/chio-labs/sqlbuild/commit/ba64a5dcc221bcf6d106b4dd69bd97d352696476))
* add python node factories ([7386f73](https://github.com/chio-labs/sqlbuild/commit/7386f7392d98317b1f464044541218409bb0fa82))
* support explicit loader names ([9af93ea](https://github.com/chio-labs/sqlbuild/commit/9af93ea815c5a8a1f296a290ccc6d2be6332756b))


### Bug Fixes

* clarify target rename cleanup ([8c3cd72](https://github.com/chio-labs/sqlbuild/commit/8c3cd720154934fc46805d75d2d75bc84d01c4f0))
* clean up remaining rename fixtures ([b9c42c4](https://github.com/chio-labs/sqlbuild/commit/b9c42c4545f88946d1b7332037226c0ea60e71d5))
* clean up target rename fallout ([f3ed2be](https://github.com/chio-labs/sqlbuild/commit/f3ed2be5e1a226c6a2d6bf4acbe7c88ad909ef3e))

## [0.25.1](https://github.com/chio-labs/sqlbuild/compare/v0.25.0...v0.25.1) (2026-06-01)


### Bug Fixes

* expose skip mode in public python APIs ([2019224](https://github.com/chio-labs/sqlbuild/commit/201922489477c1acfc242e13f89459d3f7d91601))
* expose skip mode in public python APIs ([403b4e4](https://github.com/chio-labs/sqlbuild/commit/403b4e46d8e2377ee94f20586b10cc110b193f06))

## [0.25.0](https://github.com/chio-labs/sqlbuild/compare/v0.24.0...v0.25.0) (2026-06-01)


### Features

* add cli document helper ([bbbb2cb](https://github.com/chio-labs/sqlbuild/commit/bbbb2cbf35e407b6899052723f7cdaac5c331918))
* add python check result context ([8542fcc](https://github.com/chio-labs/sqlbuild/commit/8542fcc270063f4dc9eb0d591f2438ffbc6bd30c))
* add python node contexts ([00536e7](https://github.com/chio-labs/sqlbuild/commit/00536e73330bb7abbcf85035062164fc2e640841))
* add python node executor ([4bed0fb](https://github.com/chio-labs/sqlbuild/commit/4bed0fba89e9b3c9aade7483aa3818f8b99eaf3a))
* add python node foundation ([6f0a20f](https://github.com/chio-labs/sqlbuild/commit/6f0a20f67bef9f33dd735b133daba660f51ef5c7))
* add python node graph inventory ([e8ffa75](https://github.com/chio-labs/sqlbuild/commit/e8ffa75aa457220d092f91049879cae005e5d854))
* add python node result policies ([dec97fe](https://github.com/chio-labs/sqlbuild/commit/dec97fed017095d20f4f043393cff5f6d8405d5d))
* add python node retry policy ([ba2303a](https://github.com/chio-labs/sqlbuild/commit/ba2303a3bfe29e7b0c1e54516848dee1c4f80aa5))
* add python node selector resolver ([3bd4339](https://github.com/chio-labs/sqlbuild/commit/3bd433961a9e4141ae971465860d3c531002b841))
* add python nodes playground ([f6114b1](https://github.com/chio-labs/sqlbuild/commit/f6114b19bde901aa87e8a735619649772eea95d3))
* add semantic cli style helper ([9f3e049](https://github.com/chio-labs/sqlbuild/commit/9f3e0495aa044777ef46f22900bf79634beba305))
* add task and asset decorators ([c6dcfd5](https://github.com/chio-labs/sqlbuild/commit/c6dcfd5fa72473b15c1c3605125f6f037e441198))
* add unified python sql selector validation ([53ee19c](https://github.com/chio-labs/sqlbuild/commit/53ee19c2439e40c1a794be2da7431c463447d921))
* discover check functions ([040aa55](https://github.com/chio-labs/sqlbuild/commit/040aa555710c662aa5173d776e6c20be041cb8f3))
* discover task and asset functions ([bfde31f](https://github.com/chio-labs/sqlbuild/commit/bfde31fd6bb9408a82575859c25db11ce961207c))
* enforce selectable resource uniqueness ([3332c63](https://github.com/chio-labs/sqlbuild/commit/3332c63deb38e17809f65c9cd660834d06e28e77))
* execute python checks ([806c7f5](https://github.com/chio-labs/sqlbuild/commit/806c7f588246f2d34b78d42e775ce4284c6a8b5c))
* harden python build lifecycle ([d39df74](https://github.com/chio-labs/sqlbuild/commit/d39df7469fe29945b7059431f7bc330e277bcff6))
* include python nodes in dag artifact ([18a9992](https://github.com/chio-labs/sqlbuild/commit/18a999253ba4ddf883387c95e2b073eb3bd9b8f6))
* integrate python nodes with run lifecycle ([7f7bc17](https://github.com/chio-labs/sqlbuild/commit/7f7bc17d820739fa3acf3ddc05da65fb05dc4d97))
* integrate python nodes with virtual builds ([150b2c5](https://github.com/chio-labs/sqlbuild/commit/150b2c5f52697124c388528205c70bbb822e0473))
* map python nodes in integrations ([3e5b324](https://github.com/chio-labs/sqlbuild/commit/3e5b3247763cf0389fdfb544fcf6fd9e224f0645))
* require explicit path selector roots ([d4118ab](https://github.com/chio-labs/sqlbuild/commit/d4118aba4afac1d07eb23354df1ae2f742d567e4))
* show python nodes in plan output ([abc278d](https://github.com/chio-labs/sqlbuild/commit/abc278d90d91d1b344408952f3ba922d4ac8df8f))


### Bug Fixes

* avoid stale diagnostics stderr handlers ([aa13c96](https://github.com/chio-labs/sqlbuild/commit/aa13c96d2658b2c2aac733d76aa56970ca889972))
* preserve managed source auto load expansion ([a3a8ba7](https://github.com/chio-labs/sqlbuild/commit/a3a8ba76d71546822bd06b615fffb0e049162285))
* show compile progress during builds ([e9838e8](https://github.com/chio-labs/sqlbuild/commit/e9838e8a38c8f3796d6d299f6f43a63b2654e0f6))
* stabilize python lifecycle selection ([fefca3f](https://github.com/chio-labs/sqlbuild/commit/fefca3f459ab7db87638e8e52b685c3b721d1c9e))

## [0.24.0](https://github.com/chio-labs/sqlbuild/compare/v0.23.0...v0.24.0) (2026-05-28)


### Features

* add rivers integration ([82de30c](https://github.com/chio-labs/sqlbuild/commit/82de30ca29f4cde1deba35f08d6575fa82657c62))
* add rivers integration ([9268beb](https://github.com/chio-labs/sqlbuild/commit/9268beb1cae3bd78f51f9e17241767c892d51722))

## [0.23.0](https://github.com/chio-labs/sqlbuild/compare/v0.22.1...v0.23.0) (2026-05-28)


### Features

* support virtual custom materializations ([c9a1447](https://github.com/chio-labs/sqlbuild/commit/c9a144788ad77b301c830856d917a177234f359d))
* support virtual custom materializations ([21bba32](https://github.com/chio-labs/sqlbuild/commit/21bba32086ca9ad5c175b7525679de76fced9752))


### Bug Fixes

* include virtual table functions ([68d2781](https://github.com/chio-labs/sqlbuild/commit/68d278112d008f1ece4eae744ca507dd52ad8347))
* include virtual table functions ([b667184](https://github.com/chio-labs/sqlbuild/commit/b6671848990eb8a824faf2fe636197be26a08bd4))
* seed virtual versions lazily ([0b2d683](https://github.com/chio-labs/sqlbuild/commit/0b2d683105a7777f94a4fd20675601d98811e632))
* seed virtual versions lazily ([400c161](https://github.com/chio-labs/sqlbuild/commit/400c16109bd1bc1a805c9859083c628e10b160b1))

## [0.22.1](https://github.com/chio-labs/sqlbuild/compare/v0.22.0...v0.22.1) (2026-05-28)


### Bug Fixes

* gate virtual operations on state status ([a89f806](https://github.com/chio-labs/sqlbuild/commit/a89f8063a04c54174e67dcd0f812dae968cd01f1))
* gate virtual operations on state status ([c2edad2](https://github.com/chio-labs/sqlbuild/commit/c2edad2c79a9e3806d3294b234f35676271a03b8))

## [0.22.0](https://github.com/chio-labs/sqlbuild/compare/v0.21.0...v0.22.0) (2026-05-28)


### Features

* add virtual playground template ([9aa01a4](https://github.com/chio-labs/sqlbuild/commit/9aa01a4d292faaf75059bb25aa4771eae5a7c948))
* add virtual playground template ([a4ce508](https://github.com/chio-labs/sqlbuild/commit/a4ce5088f62ea1ebe0f6077ebdfc8357f2edbf06))

## [0.21.0](https://github.com/chio-labs/sqlbuild/compare/v0.20.1...v0.21.0) (2026-05-28)


### Features

* add virtual reconcile adopt detach ([ad63d06](https://github.com/chio-labs/sqlbuild/commit/ad63d06e58d9ad80895bf238d36b96fbf535ca0c))
* harden cross-schema virtual moves ([ee7e1de](https://github.com/chio-labs/sqlbuild/commit/ee7e1de76ea2044edf11bc8989a850e8045d51ee))
* harden virtual janitor cleanup ([da58879](https://github.com/chio-labs/sqlbuild/commit/da588794601110aa935c80c0d29a7808f61280c3))
* harden virtual rollback checkpoints ([92ce8a5](https://github.com/chio-labs/sqlbuild/commit/92ce8a52d7302fa293857aa3f4623ab005936037))
* harden virtual state repair cleanup ([3f599dc](https://github.com/chio-labs/sqlbuild/commit/3f599dc8a16f26a36851abe2a7ecc417c09ab615))
* prune virtual checkpoints with janitor ([66cbd2c](https://github.com/chio-labs/sqlbuild/commit/66cbd2c842ae00a9b4efbce384892a4dcd7ca730))
* seed virtual model versions ([7e0f07f](https://github.com/chio-labs/sqlbuild/commit/7e0f07fc76223696c989109bffda0ba51bba8e18))
* version virtual functions ([33cea90](https://github.com/chio-labs/sqlbuild/commit/33cea909541ef442837259ca8dbfd13aa6ea56e5))


### Bug Fixes

* polish virtual ops output ([e9a549a](https://github.com/chio-labs/sqlbuild/commit/e9a549ab4ec1dfe05903389f4561d029521602f1))
* polish virtual reconcile output ([f298ac9](https://github.com/chio-labs/sqlbuild/commit/f298ac9ec4bb6fb6b065cb693fb475c554033ee6))
* suppress virtual fingerprint table writes ([7bae1eb](https://github.com/chio-labs/sqlbuild/commit/7bae1eb83f6dc5cd1dbd87843471b022847fdf56))


### Documentation

* mention advanced virtual environments ([21b47ee](https://github.com/chio-labs/sqlbuild/commit/21b47ee5b3073780bf8e0c4fa5a09c57768fa972))
* trim scenario selector note ([34bc6e9](https://github.com/chio-labs/sqlbuild/commit/34bc6e917b71521ab257f82a35f0df3f9c8942b6))

## [0.20.1](https://github.com/chio-labs/sqlbuild/compare/v0.20.0...v0.20.1) (2026-05-26)


### Bug Fixes

* make sqlglot a core dependency ([a6e1517](https://github.com/chio-labs/sqlbuild/commit/a6e1517888e45cd4ddd8fdd1184f798bb7a27e69))
* make sqlglot a core dependency ([25119a7](https://github.com/chio-labs/sqlbuild/commit/25119a78d5b22841d680335b9e1e3f56991002d6))
* scaffold all project resource directories ([2fefe84](https://github.com/chio-labs/sqlbuild/commit/2fefe845d66c5fd174aa08d0a20ab6ebedad836d))

## [0.20.0](https://github.com/chio-labs/sqlbuild/compare/v0.19.0...v0.20.0) (2026-05-26)


### Features

* support scenario select options ([bb64dd8](https://github.com/chio-labs/sqlbuild/commit/bb64dd84ffc328f6c85a73998db4a3f86803c2b4))
* support scenario select options ([e6a90a9](https://github.com/chio-labs/sqlbuild/commit/e6a90a9792962acb28cc95802e888ebdfff47405))


### Bug Fixes

* honor build start timestamp cursor override ([49b6396](https://github.com/chio-labs/sqlbuild/commit/49b639647cb543d21df423e0eee8074479622db4))
* honor build start timestamp cursor override ([99be657](https://github.com/chio-labs/sqlbuild/commit/99be65746f6c5dd274319383815247abc4ea1b84))
* normalize path separators for Windows compatibility + add sqb init command ([0c95ecc](https://github.com/chio-labs/sqlbuild/commit/0c95eccf74534e74e53ada17d1673060873e5677))
* normalize path separators for Windows compatibility + init command ([75faf79](https://github.com/chio-labs/sqlbuild/commit/75faf796404f4277a92859ed1bfcbc5239bff39b))

## [0.19.0](https://github.com/chio-labs/sqlbuild/compare/v0.18.0...v0.19.0) (2026-05-24)


### Features

* add ingestr integration loaders ([d824860](https://github.com/chio-labs/sqlbuild/commit/d824860cb186b9a069e42c629b3680180fdd0552))
* formalize adapter identity ([3977fad](https://github.com/chio-labs/sqlbuild/commit/3977fad13c39ab93c7d5dacda2c1074b1a5b62c5))


### Bug Fixes

* run external loaders before warehouse connections ([b4427a4](https://github.com/chio-labs/sqlbuild/commit/b4427a4188f772b71011197ab87d25de52bdf932))

## [0.18.0](https://github.com/chio-labs/sqlbuild/compare/v0.17.0...v0.18.0) (2026-05-23)


### Features

* add sqlserver adapter ([89086bc](https://github.com/chio-labs/sqlbuild/commit/89086bc49c4a91a0e7cdb18c332abf4df4a59603))
* add sqlserver adapter ([8eb0f87](https://github.com/chio-labs/sqlbuild/commit/8eb0f8729be77b00962789845a3b6cf1bfa3e54f))
* expose loaders as dagster assets ([44bf2fc](https://github.com/chio-labs/sqlbuild/commit/44bf2fcf2346e51ff9d946f7226997a56ad39757))


### Bug Fixes

* align snowflake loader identifiers ([aef8920](https://github.com/chio-labs/sqlbuild/commit/aef89209a78b88e468e700beb4a69352adb7a472))
* configure databricks source deferral fixtures ([99c8540](https://github.com/chio-labs/sqlbuild/commit/99c85400245a2c3f3e00c0cb112cf5d0f8b42137))
* configure snowflake waffle source deferral ([31c64fc](https://github.com/chio-labs/sqlbuild/commit/31c64fc5550db211005c98043893b6991bde1745))
* restore portable fingerprint ddl ([9fadc15](https://github.com/chio-labs/sqlbuild/commit/9fadc15ca4331197b7d4f6696c2399ce9703aaff))
* restore postgres real warehouse tests ([ad6f04a](https://github.com/chio-labs/sqlbuild/commit/ad6f04ab09c5208a98a2152cf860a0abde6dc4c5))


### Documentation

* document source loaders ([65f3d6e](https://github.com/chio-labs/sqlbuild/commit/65f3d6e19cd68916c508238f22deb08b98597911))
* refresh sqlbuild skill ([52a28a6](https://github.com/chio-labs/sqlbuild/commit/52a28a69919a2183ed4afbae86edd347babe072a))

## [0.17.0](https://github.com/chio-labs/sqlbuild/compare/v0.16.2...v0.17.0) (2026-05-23)


### Features

* add concurrent load and seed execution ([0efa072](https://github.com/chio-labs/sqlbuild/commit/0efa072d3193a5f9ff3503ad25b11ef41aa2421b))
* add concurrent loader dag scheduling ([2bb66e9](https://github.com/chio-labs/sqlbuild/commit/2bb66e976d040ba481ea75eb7aea78ff25cf1c77))
* add incremental source loader writes ([d4a598b](https://github.com/chio-labs/sqlbuild/commit/d4a598bbe316f4f4d1132ffc0e2a20bb46067029))
* add loader cursor override context ([44abb1b](https://github.com/chio-labs/sqlbuild/commit/44abb1b9af224153011bc78fb8fa6ebd4374cd2e))
* add source deferral for managed sources ([ad03aa8](https://github.com/chio-labs/sqlbuild/commit/ad03aa888f3f7da25187829abc044544a0c1a78d))
* add source load command ([039ab0a](https://github.com/chio-labs/sqlbuild/commit/039ab0a9624fae8625eea60f817d9d2b64dc8523))
* add source loader dag execution ([96fa268](https://github.com/chio-labs/sqlbuild/commit/96fa268102c6907f3b5f93c220f047bf8b45f8fc))
* add source loader delete insert writes ([6aed601](https://github.com/chio-labs/sqlbuild/commit/6aed60105b966ba4f95f394cdeaf9f57ba059d98))
* auto-load sources during builds ([58bc22c](https://github.com/chio-labs/sqlbuild/commit/58bc22c60f06cdc49c3a2932a4b282c2f567672c))
* batch source loader staging writes ([b28e22b](https://github.com/chio-labs/sqlbuild/commit/b28e22bd134a7b34f997bd74f916613a465570e4))
* complete loader context helpers ([66d7836](https://github.com/chio-labs/sqlbuild/commit/66d783603ef5ff6e4976a4f9f111cbd8eab665bf))
* discover source loaders ([963fcf4](https://github.com/chio-labs/sqlbuild/commit/963fcf4ead4adae297cbe7a98b316a75a66d4d46))
* enforce source loader schema changes ([feb4820](https://github.com/chio-labs/sqlbuild/commit/feb4820ec182f6016c7c0e09f2a7d2b7fbf33bcd))
* infer source loader row types ([a345d15](https://github.com/chio-labs/sqlbuild/commit/a345d151a0a3277b92c6fda988f25be93007027e))
* move source SQL rendering behind adapters ([3e57e0b](https://github.com/chio-labs/sqlbuild/commit/3e57e0bf9670de6e380c880a7ff66ab04550463b))
* stage source loader table writes ([5b2c9d6](https://github.com/chio-labs/sqlbuild/commit/5b2c9d6af09325e14e88c7f1ac5f8095a8a59ea8))


### Bug Fixes

* disambiguate source loader selection ([f79424a](https://github.com/chio-labs/sqlbuild/commit/f79424a01823be92d09810bbe62d5da18f10cd03))
* harden source loader runtime ([a0c9f46](https://github.com/chio-labs/sqlbuild/commit/a0c9f469b312ba533a36232b2c11fd806bdad607))
* pass effective config to source loaders ([689f0df](https://github.com/chio-labs/sqlbuild/commit/689f0dff2d4d2fb7e4edd90b035c1428bf8e4d1f))

## [0.16.2](https://github.com/chio-labs/sqlbuild/compare/v0.16.1...v0.16.2) (2026-05-18)


### Documentation

* update README assertion example ([34de007](https://github.com/chio-labs/sqlbuild/commit/34de00739f28fca41237c80f3b13ce8a3dff6c56))
* update README assertion example ([1bbd600](https://github.com/chio-labs/sqlbuild/commit/1bbd600d3bd7f62220a03e68111a4fa3e1bed9aa))

## [0.16.1](https://github.com/chio-labs/sqlbuild/compare/v0.16.0...v0.16.1) (2026-05-17)


### Bug Fixes

* emit skill frontmatter before generated marker ([28c7a7c](https://github.com/chio-labs/sqlbuild/commit/28c7a7c8cdd2030552f7dae2eec1381a6e169c40))
* emit skill frontmatter before generated marker ([fc57032](https://github.com/chio-labs/sqlbuild/commit/fc57032d64eb6add883a00c6ef18633d5a6665e2))

## [0.16.0](https://github.com/chio-labs/sqlbuild/compare/v0.15.0...v0.16.0) (2026-05-17)


### Features

* add MotherDuck adapter ([403d536](https://github.com/chio-labs/sqlbuild/commit/403d536c0af1a65ed793d3dc6744fb923c32e1a3))
* add MotherDuck adapter ([36b70ef](https://github.com/chio-labs/sqlbuild/commit/36b70ef0746954db09a6755e79dd9d1ba585f947))
* add PostgreSQL adapter ([2b7b1c5](https://github.com/chio-labs/sqlbuild/commit/2b7b1c5822a75eda23ab1610541ce8cdcb998802))
* complete PostgresAdapter with testcontainer tests and e2e coverage ([428405c](https://github.com/chio-labs/sqlbuild/commit/428405cc0f9a4292b22bcd361df1584ef76bf1f0))


### Bug Fixes

* address reviewer feedback on postgres adapter coverage ([e1858bd](https://github.com/chio-labs/sqlbuild/commit/e1858bdcc1220a76861103c5c4acb5e4aaf501e1))
* make shared waffle fixture warehouse portable ([d8b84fa](https://github.com/chio-labs/sqlbuild/commit/d8b84fa64bf1c51950958c772b6bfc48d7c5c81d))
* make shared waffle fixture warehouse portable ([1ad677d](https://github.com/chio-labs/sqlbuild/commit/1ad677d47caa1fdb1fc7400e32004f724f285d9e))

## [0.15.0](https://github.com/chio-labs/sqlbuild/compare/v0.14.0...v0.15.0) (2026-05-17)


### Features

* add structured execution diagnostics ([4bb1374](https://github.com/chio-labs/sqlbuild/commit/4bb13749c79fdc7a9c3cba86252f93bc2c4262a1))
* tighten contract runtime diagnostics ([e051d44](https://github.com/chio-labs/sqlbuild/commit/e051d44663baf60b702578bb866499f0e43ad674))
* validate runtime model contracts ([b298ea1](https://github.com/chio-labs/sqlbuild/commit/b298ea1c858ac96f22280f894c95e53b5223e12d))
* validate source contract metadata ([ab906f2](https://github.com/chio-labs/sqlbuild/commit/ab906f2255ee7d2970a59aa05157035abc0aa435))


### Bug Fixes

* replace raw diagnostics with structured errors ([7a10cc6](https://github.com/chio-labs/sqlbuild/commit/7a10cc6602cc159144e42b14aea92d681ac6167d))


### Documentation

* update generated sqlbuild skill ([0d1f18a](https://github.com/chio-labs/sqlbuild/commit/0d1f18ac2abd563aab9fa7257436947b6be1510c))

## [0.14.0](https://github.com/chio-labs/sqlbuild/compare/v0.13.0...v0.14.0) (2026-05-16)


### Features

* add snapshot materialization config skeleton ([c0f220e](https://github.com/chio-labs/sqlbuild/commit/c0f220ea20b7cebb338aefcaf4c392b9024c79cf))
* enforce snapshot full refresh policy ([58a30e8](https://github.com/chio-labs/sqlbuild/commit/58a30e8e0af5d8198160dbf704c1ce912f37ed96))
* execute check snapshot models ([0715946](https://github.com/chio-labs/sqlbuild/commit/07159465cfe2c4ff9f98fb27d92ea1d3a72324c2))
* execute historical check snapshots ([f1d49d6](https://github.com/chio-labs/sqlbuild/commit/f1d49d624943d4542dce975dac5f03b34d554370))
* execute historical timestamp change snapshots ([d955081](https://github.com/chio-labs/sqlbuild/commit/d95508157df6f41fa88ca5067ab2b4a7ebac1e5a))
* execute historical timestamp snapshots ([8044d9c](https://github.com/chio-labs/sqlbuild/commit/8044d9c9447996b190c22dced3be203c5d2b4c37))
* execute timestamp snapshot models ([470b7aa](https://github.com/chio-labs/sqlbuild/commit/470b7aafe7380b61a6bed385f6ef1a43943c009b))
* handle snapshot schema changes ([64f160a](https://github.com/chio-labs/sqlbuild/commit/64f160a0a421f88fadea3871b0f070b9049f6bf0))
* invalidate historical snapshot hard deletes ([e2c148d](https://github.com/chio-labs/sqlbuild/commit/e2c148ddaa1706eada97a41377d833247b21484b))
* invalidate snapshot hard deletes ([9faa501](https://github.com/chio-labs/sqlbuild/commit/9faa501dc8ff1514eecf882255ef5de4cf7dd192))
* support snapshot validity configuration ([b7fd384](https://github.com/chio-labs/sqlbuild/commit/b7fd3843f49c66e099af111221d608af1b3427ce))
* support wildcard snapshot check columns ([90630f6](https://github.com/chio-labs/sqlbuild/commit/90630f630083d012ee39132d233c6c332f73c74c))


### Bug Fixes

* preserve warehouse-specific test SQL behavior ([bce7b6c](https://github.com/chio-labs/sqlbuild/commit/bce7b6c87331c039d2d1a143eeb8b46cb95443b8))
* run snapshot delta audits before mutation ([921b69c](https://github.com/chio-labs/sqlbuild/commit/921b69cb0a1d91a9d6aaf25a145f83e40a4b7343))
* validate source cursor input columns ([fb55504](https://github.com/chio-labs/sqlbuild/commit/fb55504913bff097819211eee53ab3c66184765b))


### Documentation

* update README source names ([f2041b7](https://github.com/chio-labs/sqlbuild/commit/f2041b78b544ecdd4e8a17139cf9d69b28be2551))

## [0.13.0](https://github.com/chio-labs/sqlbuild/compare/v0.12.0...v0.13.0) (2026-05-16)


### Features

* add Dagster asset loader ([6cf6e29](https://github.com/chio-labs/sqlbuild/commit/6cf6e29cb5c4887f2fa7e82bee60bd34768fc0e6))
* add Dagster CLI resource ([c718d55](https://github.com/chio-labs/sqlbuild/commit/c718d55a706e2e205722e548ec3ee5a9346d4019))
* add Dagster playground template ([718e77d](https://github.com/chio-labs/sqlbuild/commit/718e77d2cbc14d6760b7af5dac50d1249ef234db))
* add Dagster project preparation ([df92013](https://github.com/chio-labs/sqlbuild/commit/df9201367a8359fd838c12f142941d4e7a3c11b2))
* add Dagster scenario checks helper ([75473bd](https://github.com/chio-labs/sqlbuild/commit/75473bd36455132be1df12d25a737aa112c9e10a))
* add static DAG JSON output ([1c8f497](https://github.com/chio-labs/sqlbuild/commit/1c8f49752bd72719ab3b5ff4e9c02b28fbcc1d1b))
* bridge Dagster asset selections ([2e60398](https://github.com/chio-labs/sqlbuild/commit/2e603981c9ffc2aeab241645080fbbe41d68c3d3))
* emit Dagster events from execution JSON ([4e5e1b6](https://github.com/chio-labs/sqlbuild/commit/4e5e1b62898a32a9a3d060f5b6f3aca38587ad8b))
* select Dagster scenarios from assets ([6f584c8](https://github.com/chio-labs/sqlbuild/commit/6f584c83702689d90931006ba1bae19a5b2b1407))
* stream SQLBuild output in Dagster ([b603449](https://github.com/chio-labs/sqlbuild/commit/b60344921fb88fb780239dc55aaf0d160b30a5f7))
* tag SQLBuild Dagster asset kinds ([342bb61](https://github.com/chio-labs/sqlbuild/commit/342bb613dc022dd92f242a6035b1d2918ffd4926))


### Bug Fixes

* group Dagster assets by SQLBuild project ([00c324f](https://github.com/chio-labs/sqlbuild/commit/00c324fa7feced8ae78c4fca98e89a2bfff8eccc))
* improve Dagster demo and logging ([e120222](https://github.com/chio-labs/sqlbuild/commit/e12022213990de3c4fdf45708a0dfda8d8ddf157))

## [0.12.0](https://github.com/chio-labs/sqlbuild/compare/v0.11.0...v0.12.0) (2026-05-15)


### Features

* add sqlglot cte parsing fallback ([a45c3ea](https://github.com/chio-labs/sqlbuild/commit/a45c3ea3b68ee184a1a6ce26f93b72f2fb2d4eff))
* allow scenario fixtures to sample sources ([a348eb9](https://github.com/chio-labs/sqlbuild/commit/a348eb99f82456d6203274a7785f46670d4aef40))
* allow scenario fixtures to sample sources ([cc363ca](https://github.com/chio-labs/sqlbuild/commit/cc363cad2bacdfc75b8e115682b574a226242866))

## [0.11.0](https://github.com/chio-labs/sqlbuild/compare/v0.10.0...v0.11.0) (2026-05-15)


### Features

* add macro SQL test mode ([6498527](https://github.com/chio-labs/sqlbuild/commit/64985278ed1fb46d6af50d15e24f09eea8e2d544))
* add macro SQL test mode ([1e6c6c6](https://github.com/chio-labs/sqlbuild/commit/1e6c6c6904c1b304d5c39c11d1464c6103f5a075))
* add table function SQL tests ([3b07fc6](https://github.com/chio-labs/sqlbuild/commit/3b07fc6fb61e3aae995c3cf7b6821600b1ec5b4d))
* add table function SQL tests ([8e8c1e4](https://github.com/chio-labs/sqlbuild/commit/8e8c1e4cbe28be4703dd51cd5bb938fab6e55b8a))
* add UDF SQL test mode ([150b552](https://github.com/chio-labs/sqlbuild/commit/150b55225caab527a227f5568645b8e8a8437d2f))
* add UDF SQL test mode ([5738a42](https://github.com/chio-labs/sqlbuild/commit/5738a42c16d0041dffdb7c7ff5dedc16268d74e3))

## [0.10.0](https://github.com/chio-labs/sqlbuild/compare/v0.9.0...v0.10.0) (2026-05-14)


### Features

* add skills update command ([e2546eb](https://github.com/chio-labs/sqlbuild/commit/e2546eb6b6d8963ba60c80d858612a861f667487))

## [0.9.0](https://github.com/chio-labs/sqlbuild/compare/v0.8.0...v0.9.0) (2026-05-14)


### Features

* add dbt interop debug ([8d71604](https://github.com/chio-labs/sqlbuild/commit/8d7160440446e9a242c3a67b028f50e15a8b7134))
* add dbt interop foundation ([6d548b9](https://github.com/chio-labs/sqlbuild/commit/6d548b9c386895e707fcbb3a118f24bfc9cb6c26))
* add dbt interop plan output ([9e5d012](https://github.com/chio-labs/sqlbuild/commit/9e5d0123001a9530e307e97ba485d7a88d2763cc))
* add warehouse zero copy clone support ([fef64e8](https://github.com/chio-labs/sqlbuild/commit/fef64e8dc1b2cda62c0419d793a1a7ec8cdfa030))
* build dbt combined graph ([a6ca203](https://github.com/chio-labs/sqlbuild/commit/a6ca203fd9b6f4aa989d3d059c0364048884fbc3))
* execute dbt interop run and build ([91e80a5](https://github.com/chio-labs/sqlbuild/commit/91e80a5e10cc9e9c91533c61ae0c86e919c79b23))
* execute dbt interop tests ([cd3c556](https://github.com/chio-labs/sqlbuild/commit/cd3c55678db2df8d2500300ad3624575558f1e2b))
* mock dbt refs in tests and scenarios ([0bc7d40](https://github.com/chio-labs/sqlbuild/commit/0bc7d40e8e6649390b4dd7df969dfb0343ac3ce5))
* orchestrate dbt interop plans ([92e8f39](https://github.com/chio-labs/sqlbuild/commit/92e8f39ae03f81e1b09c08c3aa463a6f61c7d042))
* refine dbt plan output ([4090fa6](https://github.com/chio-labs/sqlbuild/commit/4090fa6a927e7fcf5dada88aa7e124c3d4ed11cd))
* refine plan section layout ([0ea662c](https://github.com/chio-labs/sqlbuild/commit/0ea662c410065efa8363949014668f19e31541c0))
* resolve dbt interop selections ([87cdd3a](https://github.com/chio-labs/sqlbuild/commit/87cdd3a6c3b5f90ca3fdfa0b791be2dd1374234f))
* resolve dbt refs from manifest ([0ab4921](https://github.com/chio-labs/sqlbuild/commit/0ab49216ea0b43c2f293556132aa5074c9bd6ad7))
* route dbt interop arguments ([7fc4da3](https://github.com/chio-labs/sqlbuild/commit/7fc4da3aa2f615584c169a0781cf690ac31b1881))
* support adapter sqlglot dialect setting ([56926f3](https://github.com/chio-labs/sqlbuild/commit/56926f34bf8ad197f7c556355d87eead4a01f7fc))
* wire dbt interop plan cli ([80d72d8](https://github.com/chio-labs/sqlbuild/commit/80d72d8e4fbb0b2ec85486b71840b27a050a02bf))


### Bug Fixes

* default audit severity to error ([98f0dea](https://github.com/chio-labs/sqlbuild/commit/98f0dea12cdbc09c7ef5dbe58b79082985d5931d))
* default audit severity to error ([f9cf03f](https://github.com/chio-labs/sqlbuild/commit/f9cf03f88e00a581c74d3438c5e041bc621724ee))
* escape reference example calls ([bf8273f](https://github.com/chio-labs/sqlbuild/commit/bf8273fb9a9aec2997384d213ca6f4be37470fee))
* keep local replay error fixtures valid ([7f48d4c](https://github.com/chio-labs/sqlbuild/commit/7f48d4c48fdae80979bef3a2b2db943b06b74af5))
* recognize dbt scenario artifacts ([c1f3274](https://github.com/chio-labs/sqlbuild/commit/c1f3274db1ef82aa78f597c97bd25063ea00f6b3))
* recognize dbt scenario artifacts ([6b8a5f5](https://github.com/chio-labs/sqlbuild/commit/6b8a5f542fbe19d4a824ba3a5b310f9ad840b808))
* reject dbt refs in audits ([e384ed1](https://github.com/chio-labs/sqlbuild/commit/e384ed185e31c2e0dbbccb826bed0b40f222240c))
* remove dbt mock fixture model ([e1c3a8d](https://github.com/chio-labs/sqlbuild/commit/e1c3a8da182bb0dce71c9917ad4d29fe19e1cc6a))
* render coded dbt interop errors ([12395a1](https://github.com/chio-labs/sqlbuild/commit/12395a19e7fbbb82971b814858cace906642f192))
* require sqlglot for scenario snapshots ([7b6cf94](https://github.com/chio-labs/sqlbuild/commit/7b6cf94d4fbfad66581b0279909830aaabcf5f9a))
* resolve dbt interop paths absolutely ([c3a21ee](https://github.com/chio-labs/sqlbuild/commit/c3a21ee5e42ac9e9fe8fab79e6c0c08066a8862b))
* stop ambient dbt manifest discovery ([9e35257](https://github.com/chio-labs/sqlbuild/commit/9e35257b0e12f2c68d8525d684d2f96ac179582b))


### Documentation

* use absolute readme logo url ([a5b5d2c](https://github.com/chio-labs/sqlbuild/commit/a5b5d2c8003aa41125752a084b36865e6d7e62bc))

## [0.8.0](https://github.com/chio-labs/sqlbuild/compare/v0.7.0...v0.8.0) (2026-05-09)


### Features

* add scenario test CLI ([8ff989a](https://github.com/chio-labs/sqlbuild/commit/8ff989a4bc98fbf095b39106bf6b73f88aec071e))
* add SQL unit test assertions ([640fbcb](https://github.com/chio-labs/sqlbuild/commit/640fbcb2fdcb090bba221524af32d665427a557e))
* add waffle shop playground ([a91f805](https://github.com/chio-labs/sqlbuild/commit/a91f805ac8a0eeaf5bf830a2dfdfe0d22c85f2e0))
* clean scenario artifacts ([2293a8a](https://github.com/chio-labs/sqlbuild/commit/2293a8a97098c3fa5a90ae7314dc06f1a89875bd))
* clean scenario artifacts with janitor ([19df620](https://github.com/chio-labs/sqlbuild/commit/19df620850dee53bf09724f91a3f3469d2468e13))
* discover SQL scenarios ([d280dff](https://github.com/chio-labs/sqlbuild/commit/d280dff043714a7f48dc1b5de0c63291b06bdd68))
* execute scenario checks ([a32ad16](https://github.com/chio-labs/sqlbuild/commit/a32ad16e2607fa02c6678c4582167c8ce0118cc0))
* execute scenario model graph ([8cba144](https://github.com/chio-labs/sqlbuild/commit/8cba1444d1fa3fd0dadcdae989a69fc810206960))
* extract scenario CTE roles ([0ecbabf](https://github.com/chio-labs/sqlbuild/commit/0ecbabfba117c7eca1d3e4635e5117ac508f47b5))
* infer scenario graph requirements ([555d545](https://github.com/chio-labs/sqlbuild/commit/555d54514cb6e0e4f664040c573901dcc0ed15b6))
* load scenario project seeds ([0b52756](https://github.com/chio-labs/sqlbuild/commit/0b52756863816e7aa1d15af273619b607ea73293))
* materialize scenario fixtures ([b49179a](https://github.com/chio-labs/sqlbuild/commit/b49179a2990aeb9b6cb7fe2c48bdd2c83b7a3784))
* name scenario artifacts ([93e0cb6](https://github.com/chio-labs/sqlbuild/commit/93e0cb6de5eddafbc6b7969fce90069ddba1d63f))
* plan scenario fixture SQL ([8fd0a69](https://github.com/chio-labs/sqlbuild/commit/8fd0a69e732d03620d4fa6cc2b50e83b77a8ceb0))
* plan scenario relation overrides ([1dfb94b](https://github.com/chio-labs/sqlbuild/commit/1dfb94bc8797cf0250f517eedc91015e7040306b))
* show nested SQL unit test checks ([b096564](https://github.com/chio-labs/sqlbuild/commit/b0965646820fc96e27e4576b37e9e25bf00f7eb8))
* write scenario runtime artifacts ([8add531](https://github.com/chio-labs/sqlbuild/commit/8add531783f03dc348368f6547e61da941f0ec16))


### Bug Fixes

* keep playground install minimal ([e67a144](https://github.com/chio-labs/sqlbuild/commit/e67a14464c90653373eddd4bdfef46855802a6fc))

## [0.7.0](https://github.com/chio-labs/sqlbuild/compare/v0.6.0...v0.7.0) (2026-05-07)


### Features

* add accepted values and relationships audits ([7a12fd3](https://github.com/chio-labs/sqlbuild/commit/7a12fd3098dfe885a73f7a8922daa28e3893a1e0))
* add nullable contracts and built-in audits ([611f99a](https://github.com/chio-labs/sqlbuild/commit/611f99a689440b29af5ebe835e27de6967c60d8d))
* add spinner based CLI progress ([9cce465](https://github.com/chio-labs/sqlbuild/commit/9cce465c454895bc79a35e9bee3cadbcd2ca34b3))
* add spinner based CLI progress ([9664cd9](https://github.com/chio-labs/sqlbuild/commit/9664cd9eb608819806cc2d7f9d59d57ecedbf987))
* align config and table function names ([b011ead](https://github.com/chio-labs/sqlbuild/commit/b011eadb0b9d3991dcdf53f522bb8d6f73682974))
* align config and table function names ([ec77895](https://github.com/chio-labs/sqlbuild/commit/ec7789511c095bd1d572a570e73a5a8e5867598d))
* show progress errors below rows ([cbe4a2a](https://github.com/chio-labs/sqlbuild/commit/cbe4a2a76232c0b854a369e5af02f5ebb0fbc5d8))
* show progress errors below rows ([4908b24](https://github.com/chio-labs/sqlbuild/commit/4908b24ef7e9d627d5c354dc5ebebdc255a38991))
* unify authored SQL interpolation ([c1d7e77](https://github.com/chio-labs/sqlbuild/commit/c1d7e77ec2545877949d59288d7c942afe031de3))
* unify CLI progress output ([0695eea](https://github.com/chio-labs/sqlbuild/commit/0695eeaca6b49e15152bead00e578c1f647c4936))


### Bug Fixes

* align plan output columns ([8af7b74](https://github.com/chio-labs/sqlbuild/commit/8af7b740be77138b773fb44a4366a14bbad5d828))
* narrow function change fingerprints ([5bc5896](https://github.com/chio-labs/sqlbuild/commit/5bc58967bfa26e6330a78d4657f19a2bb4fd13ee))
* narrow function change fingerprints ([a0bf9bf](https://github.com/chio-labs/sqlbuild/commit/a0bf9bf4a020a84066078d798b9b9fc76af7b591))
* respect disabled sqlglot setting ([11ca558](https://github.com/chio-labs/sqlbuild/commit/11ca55858ac91a9be060f22b100fca4a938c80ac))


### Documentation

* add contributing guide and update logo ([4e3ce74](https://github.com/chio-labs/sqlbuild/commit/4e3ce748497d3eec80b85387f9f9e261ee715c30))
* use relative README logo path ([0203ad8](https://github.com/chio-labs/sqlbuild/commit/0203ad8ca827f8d9c23309432601ce27b27b4b82))

## [0.6.0](https://github.com/chio-labs/sqlbuild/compare/v0.5.0...v0.6.0) (2026-05-07)


### Features

* add column lineage analyzer ([f60c65d](https://github.com/chio-labs/sqlbuild/commit/f60c65d1b4fd7d7d9512d75023f829888e555fb6))
* add column lineage CLI traces ([83977a0](https://github.com/chio-labs/sqlbuild/commit/83977a048fe6dc978909b85ddbf1c619ba39468f))
* add compile contract diagnostics ([0ba4d65](https://github.com/chio-labs/sqlbuild/commit/0ba4d65e66a1df8b519ac62a6b9e2941f0998b83))
* add conservative nullability inference ([74b6bb2](https://github.com/chio-labs/sqlbuild/commit/74b6bb22a614fae5c106a48032e54107b0b8a479))
* add fast compile lineage mode ([19fb926](https://github.com/chio-labs/sqlbuild/commit/19fb9261d13bb1947b990fe35a5363957cca2bc7))
* add lineage mode metadata ([726ebb0](https://github.com/chio-labs/sqlbuild/commit/726ebb04fa08178dbf323ad1632e03c341272af4))
* improve compile output ([8bb26f9](https://github.com/chio-labs/sqlbuild/commit/8bb26f97e5770895ea472dea27f06cda3d50ff9c))
* make compile offline ([0099e0d](https://github.com/chio-labs/sqlbuild/commit/0099e0d61f458f68ba14b53531826a5ac77c9fa6))
* scope rich column lineage ([521e47a](https://github.com/chio-labs/sqlbuild/commit/521e47adfde3f6cdb42cc8b5772553df4ca20e91))

## [0.5.0](https://github.com/chio-labs/sqlbuild/compare/v0.4.0...v0.5.0) (2026-05-06)


### Features

* switch project config to TOML ([e7127b0](https://github.com/chio-labs/sqlbuild/commit/e7127b00663b4773d1897500ebc1492b25dff285))
* switch project config to TOML ([b6f208d](https://github.com/chio-labs/sqlbuild/commit/b6f208d7ca8f39a7bf9bce15c9d964a2df90f941))

## [0.4.0](https://github.com/chio-labs/sqlbuild/compare/v0.3.0...v0.4.0) (2026-05-05)


### Features

* add debug command ([b7a67f5](https://github.com/chio-labs/sqlbuild/commit/b7a67f5fbc4bcb963ac36988f6a18a9127742d91))
* add debug command ([1193f75](https://github.com/chio-labs/sqlbuild/commit/1193f75149787bac84f3907ef166409020a64814))

## [0.3.0](https://github.com/chio-labs/sqlbuild/compare/v0.2.1...v0.3.0) (2026-05-05)


### Features

* add lineage command ([9aef7d6](https://github.com/chio-labs/sqlbuild/commit/9aef7d69ad556a2ef0ec568f1aed4492a119dfff))
* add lineage command ([a0af73a](https://github.com/chio-labs/sqlbuild/commit/a0af73adfd5dba1870ff5b3b7293a78967a578c8))

## [0.2.1](https://github.com/chio-labs/sqlbuild/compare/v0.2.0...v0.2.1) (2026-05-05)


### Bug Fixes

* render README correctly on PyPI ([8abf270](https://github.com/chio-labs/sqlbuild/commit/8abf270a77aabd1040ce223fc9f377eb168bfe39))
* render README correctly on PyPI ([8251c0d](https://github.com/chio-labs/sqlbuild/commit/8251c0d6bf5b8277d36a7756c1fa95b04d1df698))

## [0.2.0](https://github.com/chio-labs/sqlbuild/compare/v0.1.0...v0.2.0) (2026-05-05)


### Features

* add --defer-to support with deferred target resolution, buildability checks, and SC026 limit fix ([2097d80](https://github.com/chio-labs/sqlbuild/commit/2097d8020b3c0aa970ab7b7b038ab2aa2534fe09))
* add --json output flag for sqb compile and sqb plan commands ([008d938](https://github.com/chio-labs/sqlbuild/commit/008d938ca6dfc53a4dbeab9aa63c5b9024a97596))
* add --verbose flag to build/run showing full model DDL and audit SQL inline ([3f3cfe0](https://github.com/chio-labs/sqlbuild/commit/3f3cfe01dd256effdf71d24200b425cd10660337))
* add adapter spine with base/strict adapters and compile assembly ([b72fbff](https://github.com/chio-labs/sqlbuild/commit/b72fbff3b15680b795ddaa864c867b451cfb9f7f))
* add append cursor boundary control ([796af13](https://github.com/chio-labs/sqlbuild/commit/796af130cfa2fa79e595023187a950043bc34336))
* add audit scheduling with attachment resolution, graph validation, and effective run scope degradation ([587d51e](https://github.com/chio-labs/sqlbuild/commit/587d51ebd44a28b8d64c5cb1413443710a52e4ec))
* add audit/test plan entries with chained test resolution and unresolved ref validation ([b1e0be7](https://github.com/chio-labs/sqlbuild/commit/b1e0be74183a454e34662c1ca675e44fcce1c3fb))
* add backfill cascade propagation with duration comparison, root cause attribution, and cross-type rules ([f27eb09](https://github.com/chio-labs/sqlbuild/commit/f27eb09435bff1a53b9eb27393271e7cb815193e))
* add BigQuery adapter support ([f79ff90](https://github.com/chio-labs/sqlbuild/commit/f79ff90b813cf751d5a5313416eb9a0be3ff60e7))
* add BigQuery warehouse parity ([1415f8e](https://github.com/chio-labs/sqlbuild/commit/1415f8e7ba8e48457d5ed0691a486212a85dee3a))
* add build executor with topo execution, failure propagation, source/end audits, and direct/staged mode support ([d31466d](https://github.com/chio-labs/sqlbuild/commit/d31466d51d55234f4a73c66dd6b59e9a49f853b2))
* add build output formatter with live progress, color support, and duration tracking ([42d1218](https://github.com/chio-labs/sqlbuild/commit/42d12183b2c3dd012f541d5cc8d753ae634bf09e))
* add buildability checks validating upstream deps exist in scope or warehouse ([00f8c99](https://github.com/chio-labs/sqlbuild/commit/00f8c9946be85cb3e79416caa86e854fb3ea2230))
* add change detection with query/schema comparison, backfill policy resolution, and SC033 cross-package import rule ([97e4582](https://github.com/chio-labs/sqlbuild/commit/97e45826398882c381f936ebf15cbf271a11c885))
* add clone command support ([350a94b](https://github.com/chio-labs/sqlbuild/commit/350a94bd2698ee6ced0bd5b3604c0597b6de6c1f))
* add compile input attachment layer ([724c936](https://github.com/chio-labs/sqlbuild/commit/724c9364d565623537a974effff6723966c4adcf))
* add compile-time sql macro expansion ([1e78559](https://github.com/chio-labs/sqlbuild/commit/1e78559591edf9c081c358760a0474206e4494a4))
* add compile-time SQL syntax validation with project, model, and CLI escape hatches ([02b16f5](https://github.com/chio-labs/sqlbuild/commit/02b16f55655936d5d706a9fbcf0878915be8c02b))
* add concurrent build scheduler with ready-queue DAG dispatch ([92ad4c4](https://github.com/chio-labs/sqlbuild/commit/92ad4c48342ee94df59e288838e5f4a20c7e2d87))
* add ctx.execute_sql() for custom materializations and require statement_recorder on adapter write methods ([353b1ea](https://github.com/chio-labs/sqlbuild/commit/353b1eaf995ee7c47c2fa1c27b8d59be2c479ca9))
* add cursor start floors ([a47cfa5](https://github.com/chio-labs/sqlbuild/commit/a47cfa5be7cf7a85718dbc46fe79c599ec56fb54))
* add cursor_type/validation/typed overrides/sql vars with StrEnum enforcement ([418925c](https://github.com/chio-labs/sqlbuild/commit/418925c3b5d9eefe33ed3303b09e647c6354810a))
* add custom materializations with @[@placeholder](https://github.com/placeholder) support and user-callable audits ([d9e1592](https://github.com/chio-labs/sqlbuild/commit/d9e1592560f6fbb31d210046f3f9c84e5fbb43e7))
* add Databricks adapter support ([e692ce6](https://github.com/chio-labs/sqlbuild/commit/e692ce64e19a7156d5c1a6ff7a41b9401107e2e7))
* add Databricks Python UDF support ([849e759](https://github.com/chio-labs/sqlbuild/commit/849e759b5aa95c26c65e733d704e3f7057f7cf3a))
* add DuckDB adapter with full method coverage and remove unused ResolutionMixin ([57ec8d9](https://github.com/chio-labs/sqlbuild/commit/57ec8d97ad5a12d254c492c8ceccadde2797eb18))
* add e2e tests for all CLI commands and fix --project-dir relative database path resolution ([170b4b5](https://github.com/chio-labs/sqlbuild/commit/170b4b564c2e61462f12917b6a7b82fb37d4fbca))
* add environment diff command support ([c46fdca](https://github.com/chio-labs/sqlbuild/commit/c46fdca731bcfef3d30242c14337e7c76afd47b9))
* add executor build runtime stage 1 spec and validation enums, settings, audit severity/run_scope resolution, and non-incremental config guards ([70172f1](https://github.com/chio-labs/sqlbuild/commit/70172f160f3da29b9b7aa1ef882743e70f006d0f))
* add fingerprint storage with per-schema read/write and hash computation ([727b2d5](https://github.com/chio-labs/sqlbuild/commit/727b2d5857fa804035f5b9ff5ae815b911807278))
* add incremental executor with delta/DML lifecycle, schema change handling, and adapter DDL methods ([cf20aec](https://github.com/chio-labs/sqlbuild/commit/cf20aec008dd817599c313f6163a939dad10f203))
* add Layer 5 ref resolution with cursor bounds, source CAST wrapping, and batched snapshot gathering ([4bf9975](https://github.com/chio-labs/sqlbuild/commit/4bf9975a22c95845b4d864770f4f962802df9daf))
* add Layer 6 materialization strategy, plan output, and execution plan orchestration ([4061622](https://github.com/chio-labs/sqlbuild/commit/4061622247faced889fd5504264a54013f2c3672))
* add manifest writer module with dbt v12-compatible serialization ([32f20f2](https://github.com/chio-labs/sqlbuild/commit/32f20f2581edf2c72f8e99bfc7f33c5159059814))
* add max concurrency project setting ([43b3ab5](https://github.com/chio-labs/sqlbuild/commit/43b3ab5d598876d59774217a5b8eea53845cae24))
* add microbatch executor with sentinel substitution, cursor-range delete_insert, and batch splitting ([d1eb879](https://github.com/chio-labs/sqlbuild/commit/d1eb87987412ddb5ef3c42539514b2dcd6d2321c))
* add model target context to compile templates ([45db2e9](https://github.com/chio-labs/sqlbuild/commit/45db2e99ab8f41ab23c3d395d87259e9d55caedd))
* add on_progress callback to custom materialization context ([e717ff5](https://github.com/chio-labs/sqlbuild/commit/e717ff5a6b7b45808953ee12b7112866ff467fba))
* add optional sqlglot test projection parsing ([b75f9d7](https://github.com/chio-labs/sqlbuild/commit/b75f9d7581686b351fcc941c9e23f780ba0aaaa3))
* add path:folder selector resolution and --no-sql-validation CLI flag ([d6b3951](https://github.com/chio-labs/sqlbuild/commit/d6b39515e734d9cf699b3ee2071c881745b42959))
* add plan display before build execution and use_color support on plan formatter ([752bbad](https://github.com/chio-labs/sqlbuild/commit/752bbad4f6ee7a525f7cd41d540ea7846a85bba7))
* add planner graph helpers with topo sort, expansion, and path finding ([3fcab8e](https://github.com/chio-labs/sqlbuild/commit/3fcab8eb25de793c96dfc26d13a42246a6b62493))
* add planner-ready compiled resource models and dependency helpers ([fee76a9](https://github.com/chio-labs/sqlbuild/commit/fee76a97888988a0ec9e6c5ec11f1f098c003459))
* add project-local adapter discovery ([ea7d06d](https://github.com/chio-labs/sqlbuild/commit/ea7d06d45a4dc446ce8190f2f3a6cc6a4ffc2b58))
* add Python UDF support ([e9c8e22](https://github.com/chio-labs/sqlbuild/commit/e9c8e224b152653071a1f653501f1b9ba654cbe2))
* add query command ([c80a508](https://github.com/chio-labs/sqlbuild/commit/c80a508fcaec051a7aaff9a54f0002a090bba239))
* add query command ([ffe1435](https://github.com/chio-labs/sqlbuild/commit/ffe143545ffb0d8dab2ff77ef496601dc99d7ff3))
* add raw schema metadata discovery ([22811f8](https://github.com/chio-labs/sqlbuild/commit/22811f8eba52a603901025e82d11bfcca5e437e1))
* add raw source discovery parsing ([0ff1185](https://github.com/chio-labs/sqlbuild/commit/0ff11850d0d0184c8906f096f668b46eb15792b8))
* add raw sql audit discovery parsing ([e62b123](https://github.com/chio-labs/sqlbuild/commit/e62b1233d2f1cc66c513c3a07395cd4d72b1420a))
* add rich diff summary output ([9743b7b](https://github.com/chio-labs/sqlbuild/commit/9743b7b4fe06579d9a649979ef8a0b22b58a8fda))
* add runtime audit rendering with relation overrides, AuditOutcome enum, and AuditExecutionResult model ([8272844](https://github.com/chio-labs/sqlbuild/commit/82728445a5582a8d3270b6927d081a316027cc4b))
* add runtime SQL statement recorder ([f3e943e](https://github.com/chio-labs/sqlbuild/commit/f3e943ed33ca9697a042970b001d3fa7a224cbae))
* add safe janitor cleanup command ([ec1e02c](https://github.com/chio-labs/sqlbuild/commit/ec1e02ccfb89681a7ffa9b0820b50b8c2d125409))
* add seed target overrides ([4c89d0c](https://github.com/chio-labs/sqlbuild/commit/4c89d0ca21dcc0031a9047a5402090f4fea40689))
* add selector parsing and scope resolution with union, intersection, and exclude ([fe8a17b](https://github.com/chio-labs/sqlbuild/commit/fe8a17b6e13627335ecbe5e3b6d0a43f8aac4b76))
* add shared type normalization ([3a3103a](https://github.com/chio-labs/sqlbuild/commit/3a3103a22072686f10bf688b24328191dcbd6c18))
* add shared type normalization ([ac7d895](https://github.com/chio-labs/sqlbuild/commit/ac7d89533bdd0a0e873ebce77496fa626553c5fd))
* add snowflake adapter support ([0da4ecf](https://github.com/chio-labs/sqlbuild/commit/0da4ecf94528212b59262d640b40cfe23f5aac9a))
* add source quality metadata parsing ([6ec1e1e](https://github.com/chio-labs/sqlbuild/commit/6ec1e1e76834998e47fe83c094d580b5a59c1dd8))
* add sqb compile command with pipeline orchestration, target writer, and adapter defaults ([2446785](https://github.com/chio-labs/sqlbuild/commit/2446785ad6861c2286d027db6125f9aedc2def09))
* add sqb plan command with compact/verbose output, waffle_shop example, and seed ref fixes ([038314b](https://github.com/chio-labs/sqlbuild/commit/038314b788a5da3d15616cfc9d57a75d0ebfaf47))
* add SQL table functions ([52aaadd](https://github.com/chio-labs/sqlbuild/commit/52aaaddbc11b7017a0790f4742f70af789a41667))
* add SQL table functions ([d6e9a04](https://github.com/chio-labs/sqlbuild/commit/d6e9a0468bc8195e2117a1d8409614910b6d667f))
* add SQL UDF resources ([24149b0](https://github.com/chio-labs/sqlbuild/commit/24149b001c7cbe565fda2b66f521932a68f04158))
* add sql-style model headers ([7a80177](https://github.com/chio-labs/sqlbuild/commit/7a801779042dbd5ed18e2729ed695b4b123760de))
* add sqlbuild as an alias for sqb CLI entry point ([d69535e](https://github.com/chio-labs/sqlbuild/commit/d69535ed71738dc9150e60d8e3df089e43d6bf81))
* add sqlglot column inference for schema change detection with source attribution ([c68ef74](https://github.com/chio-labs/sqlbuild/commit/c68ef743c843ac144bd4494012d36043a530229d))
* add table executor with staged/direct lifecycle, type enforcement, audit execution, hooks, and fingerprint write ([36de9f2](https://github.com/chio-labs/sqlbuild/commit/36de9f27361b75138e7f294a65d9abc3de6bc1ca))
* add template expression helpers ([23b3a2b](https://github.com/chio-labs/sqlbuild/commit/23b3a2be6b4ffa18f1d71c18494f9c8042b33496))
* add transaction() context manager and transactional atomicity tests ([497b613](https://github.com/chio-labs/sqlbuild/commit/497b613d5349038b1079da919095cbc895c59af2))
* add type_enforcement flag to schema change detection for yml vs inferred precedence ([c97e8d3](https://github.com/chio-labs/sqlbuild/commit/c97e8d36638024694c15d5d57cebb17e8c7bc45e))
* add view executor, SQL unit test executor, and planner test ordering for Stage 8 ([38890d8](https://github.com/chio-labs/sqlbuild/commit/38890d89fce9b06baeff2087e09ec33815d353b3))
* add warehouse cursor type consistency check with heuristic and sqlglot classification ([0726216](https://github.com/chio-labs/sqlbuild/commit/0726216864c2707c61ced52ad077afaacb35896c))
* add warehouse snapshot gathering with bulk relation, column, and fingerprint reads ([c09e764](https://github.com/chio-labs/sqlbuild/commit/c09e764ae609e6ae7fe9963b02251d7583c16044))
* attach defaults and path defaults to compile model inputs ([8aec92c](https://github.com/chio-labs/sqlbuild/commit/8aec92c7fcbc0cd61e747efea1ce4abb366c0461))
* bootstrap repo and port convention checkers ([4967f63](https://github.com/chio-labs/sqlbuild/commit/4967f63fde8d68b1947f03988b63346ef9a73280))
* compile attached generic audits ([b619e53](https://github.com/chio-labs/sqlbuild/commit/b619e539e061f7d4df5b7a6b5af1dc0176b8f1c2))
* compile test and audit sql surfaces ([9482476](https://github.com/chio-labs/sqlbuild/commit/9482476fd72e54daf06e9fd027ce76e6b4c50272))
* default audits to delta and final ([25099c2](https://github.com/chio-labs/sqlbuild/commit/25099c2669679b683ad5fb1b0cba605504343a79))
* enforce typed source columns by default ([6d80f38](https://github.com/chio-labs/sqlbuild/commit/6d80f3898148b7667e6c388e0194e8fe440aae9e))
* enforce typed source columns by default ([4fd4e9b](https://github.com/chio-labs/sqlbuild/commit/4fd4e9b2d2fe03dc0017b435d9e1bc220ec85be6))
* expand compile templates in config layers ([f21b124](https://github.com/chio-labs/sqlbuild/commit/f21b124a2f1f7c822b4607fc41556180c47af97c))
* expand diff examples and samples ([884693f](https://github.com/chio-labs/sqlbuild/commit/884693f0c35da2ded25542dd797940870a516b71))
* expand discovery parsing and cli error handling ([69f23e2](https://github.com/chio-labs/sqlbuild/commit/69f23e2d34a029fa536e1b21047b8027ea756442))
* expand path selector endpoint syntax ([938ec22](https://github.com/chio-labs/sqlbuild/commit/938ec22979fdb9899b89450ddfc1e00bbb67db49))
* expand SQL UDF compile inputs ([9d6f2df](https://github.com/chio-labs/sqlbuild/commit/9d6f2df51a58c2f3b2209608af1c567548ed9242))
* extract logical sql references during compile ([01517e6](https://github.com/chio-labs/sqlbuild/commit/01517e6e8fee2c43cc735d5889b0b3c5990260d5))
* extract sql test cte semantics during compile ([65b789a](https://github.com/chio-labs/sqlbuild/commit/65b789a3290f842e616f40502c0e62d5eb9c6712))
* filter warehouse metadata by selected scope ([e10cd8a](https://github.com/chio-labs/sqlbuild/commit/e10cd8a3c26aab5c40bc8a32c522e7884a54663d))
* finish lifecycle event logging ([d907eb5](https://github.com/chio-labs/sqlbuild/commit/d907eb551b26b55df768716a9488246552bd97a7))
* guard unit test sql length ([7af7856](https://github.com/chio-labs/sqlbuild/commit/7af7856d0bd02cafc3f1d0cd4278abb6664fcdbc))
* improve chained sql test output ([2732950](https://github.com/chio-labs/sqlbuild/commit/273295085e52d4775bd879e53f5774edf1186625))
* make seed resources explicit ([f635894](https://github.com/chio-labs/sqlbuild/commit/f635894b5ea598b6271c8aaa9dcbabde50033e69))
* move model metadata into headers ([18d5481](https://github.com/chio-labs/sqlbuild/commit/18d54813b09d22c04112a19934041fc6920e619e))
* move model metadata into headers ([dd7f980](https://github.com/chio-labs/sqlbuild/commit/dd7f9808e37feef27585341fb8862ea4aff478dc))
* move statement recording into adapter write methods ([e2c6625](https://github.com/chio-labs/sqlbuild/commit/e2c66250bcc7c1f9665ab79d8eafddce0741e194))
* redesign plan formatter with grouped output, cascade display, microbatch labels, and enum-only domain strings ([08004cc](https://github.com/chio-labs/sqlbuild/commit/08004cc13f8986d9763724586c1b170acf203920))
* refine debug diagnostics output ([306506b](https://github.com/chio-labs/sqlbuild/commit/306506bcfac4635ed8de5d0bafc944395812217c))
* resolve compile environment and vars layering ([67931de](https://github.com/chio-labs/sqlbuild/commit/67931de95e403a175af5f64aedc203f97d6772b0))
* show delta/final audit phases with batch counts and aggregate microbatch audit results ([30bfde1](https://github.com/chio-labs/sqlbuild/commit/30bfde146d30bad70e3b976312d4f485d6e7f33c))
* show executed lifecycle SQL in verbose output ([509cc03](https://github.com/chio-labs/sqlbuild/commit/509cc039bc63d797b46efbcd67a78cd2147e2e7d))
* split early run context from target templates ([9b30f31](https://github.com/chio-labs/sqlbuild/commit/9b30f31572b489e1b08e72aa7e0fa9cae0229fe6))
* support double quoted model header strings ([5212d40](https://github.com/chio-labs/sqlbuild/commit/5212d40b299f26c5834d5dfb4d980fb0e1d714e6))
* support expression-backed sources ([2d8a693](https://github.com/chio-labs/sqlbuild/commit/2d8a69355a18ea48905568704e2af417fcf7f860))
* support local connection settings ([fa900cd](https://github.com/chio-labs/sqlbuild/commit/fa900cdcb08d24d8cf8ba3d34dba494596983c7a))
* support local environment overrides ([fd84b1e](https://github.com/chio-labs/sqlbuild/commit/fd84b1eced7b8f0e8a2dd8fe27b9bad4187a477c))
* support local environment overrides ([deeb521](https://github.com/chio-labs/sqlbuild/commit/deeb521993167a472480dd8a8080e178d4835d67))
* support seed mocks in SQL tests ([ddeea1c](https://github.com/chio-labs/sqlbuild/commit/ddeea1cc327375858604475146e6d1809ea794aa))
* support sql test macro mocks ([d4b7c84](https://github.com/chio-labs/sqlbuild/commit/d4b7c84c0990db71e2ec35b29f0beead1aa70e66))
* UNFINISHED (trying to introduce lifecycle events) ([aafbdba](https://github.com/chio-labs/sqlbuild/commit/aafbdba89b0130cafb3af4f8719c782fda1c08e1))
* use environment range for diff ([7abe590](https://github.com/chio-labs/sqlbuild/commit/7abe5901418580d732b461ac3dc63ea06718c917))
* use environment range for diff ([12b76ef](https://github.com/chio-labs/sqlbuild/commit/12b76ef00f3ff2a33eb4544a072f98410928368a))
* validate discovery conflicts and seed metadata ([9dd6622](https://github.com/chio-labs/sqlbuild/commit/9dd6622abe1ffb79ce7f226066e5b2e0438e3fbf))
* validate seed csv headers in discovery ([e2357a5](https://github.com/chio-labs/sqlbuild/commit/e2357a51d3fd2c80a6e33061445648ffadd808e8))
* wire CLI commands for build, run, test, audit, and seed ([4d82460](https://github.com/chio-labs/sqlbuild/commit/4d82460bfe9a8522c57321f674bda4145b539688))
* wire custom materialization loading through compile pipeline and add waffle shop example with e2e coverage ([dad1f75](https://github.com/chio-labs/sqlbuild/commit/dad1f75d79883e397431c3e786f8de89a8abc25d))
* write runtime SQL artifacts after build and run ([293a29c](https://github.com/chio-labs/sqlbuild/commit/293a29ce3b3d351d7cee60d84416487d6f24da78))


### Bug Fixes

* align query fingerprint tracking ([a3307bc](https://github.com/chio-labs/sqlbuild/commit/a3307bc30885c0e1a43600b140b9d76ba502bb22))
* clarify audit failure messaging ([4c2a090](https://github.com/chio-labs/sqlbuild/commit/4c2a0909540111b9c67827f611b189f7419937e3))
* clarify CLI errors and DuckDB UDF fingerprints ([82921f9](https://github.com/chio-labs/sqlbuild/commit/82921f9423f975b0fd34d20601ee1a2648052d35))
* clarify CLI errors and DuckDB UDF fingerprints ([4d5801e](https://github.com/chio-labs/sqlbuild/commit/4d5801eeb1c99dc97044268dafef78b43959512a))
* coarsen mixed timestamp cursor replay ([a53901e](https://github.com/chio-labs/sqlbuild/commit/a53901eed994d2dc030c67e11b6c1848fe78b0e9))
* consolidate duplicate _get_materialization_type and add advanced custom materialization tests ([b9d3f9d](https://github.com/chio-labs/sqlbuild/commit/b9d3f9d987122484f26782060e167d0f999a1454))
* correct SKIP semantics, enforce incremental strategy, fix deferred cursor resolution ([bc7c344](https://github.com/chio-labs/sqlbuild/commit/bc7c3448b94618082ab0625bd4bd0eccd6a5de19))
* enforce cascade backfill planning ([fa18cbb](https://github.com/chio-labs/sqlbuild/commit/fa18cbbc9e03ac7ed33502d94dbb32f7e5050653))
* enforce cascade backfill planning ([214e294](https://github.com/chio-labs/sqlbuild/commit/214e29441ab972ab146475b8112de789f4eb7a29))
* handle runtime-owned cursor filters on first build ([e7b9202](https://github.com/chio-labs/sqlbuild/commit/e7b9202175cc0145735a9306237b8c041cfb4ad6))
* harden microbatch full-refresh execution ([43aa3fc](https://github.com/chio-labs/sqlbuild/commit/43aa3fca70b26fc6878f03040a5ccad52d7e4ef9))
* improve CLI output formatting and add Execution section header ([f3a67f3](https://github.com/chio-labs/sqlbuild/commit/f3a67f33864cddb4673a02b35cde9ee4a645cb49))
* improve plan/execution CLI output visual hierarchy and spacing ([eb1b0ed](https://github.com/chio-labs/sqlbuild/commit/eb1b0edcff08543328b22a7a135460870900d87f))
* improve standalone audit and test output with model grouping and consistent header styling ([c0475ae](https://github.com/chio-labs/sqlbuild/commit/c0475aec81f58e29592e5254e7c28f179512dc16))
* improve warehouse planning feedback ([70fc2a4](https://github.com/chio-labs/sqlbuild/commit/70fc2a46a0f3d2ebdd62611a87741142a1ef43a5))
* improve warehouse planning feedback ([17dd900](https://github.com/chio-labs/sqlbuild/commit/17dd90029a297d4d5df5e7518e7f22ffeb9897fb))
* indent audit and test sub-lines for clearer visual nesting under parent model ([bf2a2c7](https://github.com/chio-labs/sqlbuild/commit/bf2a2c7814fae9aa2e7a10b83964a81412e81db7))
* polish plan selectors and runtime artifacts ([f2f0633](https://github.com/chio-labs/sqlbuild/commit/f2f0633da597634a6a33863635adcc1a2f76345e))
* propagate UDF definition changes ([5e87a9c](https://github.com/chio-labs/sqlbuild/commit/5e87a9c08d105d47f44bf226f81497d7c3d77470))
* propagate UDF definition changes ([12e2125](https://github.com/chio-labs/sqlbuild/commit/12e2125296dff4cf009a1e3af86424f7e194b591))
* refine query change warning behavior ([6c2a193](https://github.com/chio-labs/sqlbuild/commit/6c2a19383ae04847fad1586cf6797d6eb4f5f736))
* refresh latest tracked partition ([9ff283e](https://github.com/chio-labs/sqlbuild/commit/9ff283e60faff82878098f690c4c7d46b883a630))
* reject unsupported dbt refs ([4717d3b](https://github.com/chio-labs/sqlbuild/commit/4717d3ba301af8079b08e04bf4b863a412b1789b))
* remove dead test helpers, deduplicate write_repo_files into shared fixture, and strengthen ast hash test ([e5daeb2](https://github.com/chio-labs/sqlbuild/commit/e5daeb245b0f1233270153cf1e0a035389940f87))
* resolve model-backed cursor inputs at runtime ([423f9ff](https://github.com/chio-labs/sqlbuild/commit/423f9ff442457e51095dbec98f1580b9c2f7cbb7))
* scope snowflake test markers ([9ee43c2](https://github.com/chio-labs/sqlbuild/commit/9ee43c2ff0b71b74df887337ff6853c3c64d3ce5))
* show incremental strategy annotation on full-refresh build output ([288d8c2](https://github.com/chio-labs/sqlbuild/commit/288d8c2788a1007fb64397cd1113f0c98b38f9f2))
* show model count in audit and test command headers ([f528515](https://github.com/chio-labs/sqlbuild/commit/f528515ba1fe0562e2ef0a662594fb2d68d4b927))
* show seed failures and default quotechar ([cabd72c](https://github.com/chio-labs/sqlbuild/commit/cabd72c6dc78320d1dfe8546633d9c1f55704bcd))
* stabilize SQL tests with Snowflake UDFs ([239fa16](https://github.com/chio-labs/sqlbuild/commit/239fa16786dc45737b15e637e824d2d74e0cbf87))
* tighten config validation ([6adc4c2](https://github.com/chio-labs/sqlbuild/commit/6adc4c23ade8cc1613701866badbb41e0c26ab6b))
* use BigQuery copy promotion ([a4ccff9](https://github.com/chio-labs/sqlbuild/commit/a4ccff94258dbd7503ecb1b4039045e74e3d8c50))
* use BigQuery copy promotion ([386deb4](https://github.com/chio-labs/sqlbuild/commit/386deb49ebbbf625f55847dac0ca63b48240ae3f))
* use BigQuery MERGE for delete insert ([a0d1283](https://github.com/chio-labs/sqlbuild/commit/a0d12838dfc8165279b83e4103939e4e648c23dd))
* use BigQuery MERGE for delete insert ([da62a51](https://github.com/chio-labs/sqlbuild/commit/da62a51af74dc93ab8c5679572b663b56039a94b))
* use dynamic column widths in build progress output for better terminal usage ([0c89ad0](https://github.com/chio-labs/sqlbuild/commit/0c89ad002a596d174c3125b66296f277e326dee0))
* validate cursor input names ([ec1a97a](https://github.com/chio-labs/sqlbuild/commit/ec1a97ab2d284eba42dbce91a6418970d9e31e48))
* validate declared inline source columns ([6969e03](https://github.com/chio-labs/sqlbuild/commit/6969e039d202bbab76fd6ed2267bf94f55bcb528))
* validate declared inline source columns ([da58065](https://github.com/chio-labs/sqlbuild/commit/da58065da0bbb6b6de5fa225772fca1f9978246e))
* validate hook sql at compile time ([6c370d1](https://github.com/chio-labs/sqlbuild/commit/6c370d1f51a5702295c5be7a3f7e59c877baee09))
* validate relation source metadata columns ([a0ed2c0](https://github.com/chio-labs/sqlbuild/commit/a0ed2c015421db8641143cb6761b70ab5c7941d2))
* wrap multi-statement DML in transactions for atomicity ([884bfbc](https://github.com/chio-labs/sqlbuild/commit/884bfbcfbf2cc7e639b1e8dc58cb960baefc567e))


### Documentation

* add project logo ([5e629c7](https://github.com/chio-labs/sqlbuild/commit/5e629c726fd637937800a0533f3959a04471e724))
* capture runtime SQL recording plan ([935e2d3](https://github.com/chio-labs/sqlbuild/commit/935e2d3cd557b9bd68fd0830d3c1fb5a802b8c36))
* enlarge README logo ([e6daafb](https://github.com/chio-labs/sqlbuild/commit/e6daafbc78cfb4306514760bd99cd0f50dfba27b))
* expand project README ([968b5f9](https://github.com/chio-labs/sqlbuild/commit/968b5f9bb905c9554af777d8a2312b67f5f00b2c))
* update feature overview ([607da90](https://github.com/chio-labs/sqlbuild/commit/607da901837f0dccbb5060f294b14d487da2408b))
* update README logo asset ([cce1d12](https://github.com/chio-labs/sqlbuild/commit/cce1d12df7289fcde8a7da42ae1f606ea206a0cd))
* update README positioning ([89fea65](https://github.com/chio-labs/sqlbuild/commit/89fea658c15dbd84450b554fed6bea163dfbbbfc))
* update README positioning ([832153e](https://github.com/chio-labs/sqlbuild/commit/832153e0bebbdbcade455c8d45a628a3f9bee923))

## Changelog

Release notes are managed by release-please.
