# The dictionaries in SalmOS

These five came from the registry of npm, and SalmOS has them exactly as they are there. Each package has its word list (`index.dic`),
its rules (`index.aff`) and its licence, and that is also all of its source. They are in
[`crates/os-adapters/dictionaries`](https://github.com/daniprol/salmos/tree/main/crates/os-adapters/dictionaries).

| Language | Package | Made by | Licence |
| :-- | :-- | :-- | :-- |
| English (United States) | [dictionary-en 4.0.0](https://www.npmjs.com/package/dictionary-en/v/4.0.0) | Kevin Atkinson and others, [SCOWL](http://wordlist.sourceforge.net) | [MIT and BSD](dictionary-en.txt) |
| English (United Kingdom) | [dictionary-en-gb 3.0.0](https://www.npmjs.com/package/dictionary-en-gb/v/3.0.0) | Kevin Atkinson and others, [SCOWL](http://wordlist.sourceforge.net) | [MIT and BSD](dictionary-en-gb.txt) |
| Spanish | [dictionary-es 4.0.0](https://www.npmjs.com/package/dictionary-es/v/4.0.0) | Santiago Bosio and others, [RLA-ES](https://github.com/sbosio/rla-es) | [One of three](dictionary-es.txt). SalmOS uses it under the [MPL 1.1](MPL-1.1.txt) |
| French | [dictionary-fr 3.0.0](https://www.npmjs.com/package/dictionary-fr/v/3.0.0) | Olivier R. and others, [Grammalecte](https://grammalecte.net) | [Its words](dictionary-fr.txt), [MPL 2.0](MPL-2.0.txt) |
| Portuguese (Portugal) | [dictionary-pt-pt 2.0.0](https://www.npmjs.com/package/dictionary-pt-pt/v/2.0.0) | José João de Almeida, Rui Vilela, Alberto Simões, [Projeto Natura](http://natura.di.uminho.pt) | [One of three](dictionary-pt-pt.txt). SalmOS uses it under the [MPL 1.1](MPL-1.1.txt) |

The dictionaries for German, Italian and Galician are under the GPL. They are no part of SalmOS and of its downloads. When somebody wants one, their SalmOS
gets it from the registry of npm, and says before which licence it has.
