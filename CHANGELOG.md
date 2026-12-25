# Changelog

## [0.2.2](https://github.com/hector-lachambre/trame/compare/v0.2.1...v0.2.2) (2026-12-25)

### Bug Fixes

* finish the links, the titles of the lanes and the captions of the commits ([5a07a8b](https://github.com/hector-lachambre/trame/commit/5a07a8bbc26d26036947905072d9674a35d31f6b))
* refuse a letter that the font lacks where it is written, in every text ([d686168](https://github.com/hector-lachambre/trame/commit/d686168114cbf35509040c423bf84cb08a46ff3e))
* **sequence:** keep a call to itself on the page ([08e2390](https://github.com/hector-lachambre/trame/commit/08e239037e76bd4da02dd1100246ff7195cc3c07))

## [0.2.1](https://github.com/hector-lachambre/trame/compare/v0.2.0...v0.2.1) (2026-12-24)

### Performance Improvements

* look for a position for every label before comparing them ([6b936fa](https://github.com/hector-lachambre/trame/commit/6b936fa701f6ce226db5bb406eb381b82eddabdd))

## [0.2.0](https://github.com/hector-lachambre/trame/compare/v0.1.0...v0.2.0) (2026-12-24)

### Features

* add a VS Code extension and a language server ([7f53bba](https://github.com/hector-lachambre/trame/commit/7f53bbad67c343e836f931451e2ebef4a1ee7a72))
* add trame diff to draw what changes between two sources ([e9d97da](https://github.com/hector-lachambre/trame/commit/e9d97dada6cec185eb14fc15e81acd01f4ea6a0e))
* number the steps or the links, and name the phases of a process ([8dfb6b8](https://github.com/hector-lachambre/trame/commit/8dfb6b8072a5d1d1f8f34721501ad8c6c87ac040))

### Bug Fixes

* keep arrowheads clear of the sloping sides of a decision ([2a009cd](https://github.com/hector-lachambre/trame/commit/2a009cd237b5a5f115aa5739b387f9c19a66081c))

## [0.1.0](https://github.com/hector-lachambre/trame/compare/v0.0.0...v0.1.0) (2026-12-24)

### ⚠ BREAKING CHANGES

* write options between brackets and let each kind declare its own grammar

### Features

* add the architecture-delta kind ([ad6a06c](https://github.com/hector-lachambre/trame/commit/ad6a06c549de0c7b09092828b89037afa5c9d546))
* add the entities kind for data models ([4e2a137](https://github.com/hector-lachambre/trame/commit/4e2a1377f3448ceddb23a8c6bb102f0409f287bd))
* add the git-graph kind for branching strategies ([d407407](https://github.com/hector-lachambre/trame/commit/d407407d044eb8391ca9a9c88522dad7928b0c78))
* add the states kind for state machines ([f004277](https://github.com/hector-lachambre/trame/commit/f00427776ff21edeba2301cf71653267eff4b5bf))
* add the swimlane kind for processes across teams ([b94c280](https://github.com/hector-lachambre/trame/commit/b94c280915fa5baf583674a5535d7da621a02a4e))
* add the timeline kind for events and periods ([2493f20](https://github.com/hector-lachambre/trame/commit/2493f201241fb10331e172be19c0445b24623e26))
* compare two versions in every kind of graph and in sequences ([ea36c25](https://github.com/hector-lachambre/trame/commit/ea36c250aca6be54fee9e077ca18f0ff2e633ec2))
* **git-graph:** draw the branches with Bézier curves ([8818b3d](https://github.com/hector-lachambre/trame/commit/8818b3dec26bef435d1a7f05a639ace79cae616d))
* keep the links of a delta inside their group and readable when dashed ([032395a](https://github.com/hector-lachambre/trame/commit/032395aadd71bcf0c3eeb9f5b754bc14845693c2))
* redraw timelines with thin bars and one shared scale ([cee7183](https://github.com/hector-lachambre/trame/commit/cee71831c72ae72ec7c1afc1f70538392ca03370))
* **sequence:** add asynchronous messages and combined fragments ([ca715ba](https://github.com/hector-lachambre/trame/commit/ca715baef36a48f52b3311ce5fd9fd5c7b92146b))
* **states:** keep labels apart and add three examples ([981d935](https://github.com/hector-lachambre/trame/commit/981d93575725036305ba4ae718b94475a12475e2))
* write options between brackets and let each kind declare its own grammar ([908e075](https://github.com/hector-lachambre/trame/commit/908e0751117f132b1e25c50afb78a88c2ce641fb))
