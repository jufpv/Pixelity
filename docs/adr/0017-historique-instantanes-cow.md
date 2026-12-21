# ADR-0017 — Historique par instantanés COW et gestes coalescés

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur
- **Jalon** : M3

## Contexte

`docs/PLAN.md` §5 (M3) demande un « historique par commandes réversibles,
coalescence des gestes, undo/redo journalisé » et une pile « bornée par la
mémoire (pas par le nombre) ». La session M2 ne conservait qu'une liste
d'étiquettes et un index : annuler ne restaurait rien.

Deux familles d'options existent :

- **commandes inverses** : chaque commande sait produire son inverse ; mémoire
  minimale, mais chaque opérateur de M4–M8 doit être écrit deux fois et les
  commandes composites (macros) deviennent fragiles ;
- **instantanés** : on conserve l'état complet avant/après ; trivialement
  correct, coût mémoire maîtrisé si les pixels sont partagés (COW).

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| Commandes inverses | mémoire minimale, journal compact | double implémentation, bugs d'inverse | élevé sur les outils continus |
| Instantanés complets (copie profonde) | simple, exact | mémoire prohibitive | budget dépassé |
| Instantanés COW (`Arc`) + transactions | simple, exact, coût = tuiles modifiées | pile non sérialisable telle quelle | faible |
| Snapshot périodique + journal | reprise après crash | complexité, latence | M6 |

## Décision

- `pixelity_core::undo::DocHistory<T>` conserve des **instantanés** de l'état
  documentaire (`layers`, `applied`, `controls`, `content`).
- Les pixels sont partagés : `ContentMap` ne contient que des `Arc<TileGrid>`,
  eux-mêmes des `Arc<Tile>`. Cloner un état ne duplique aucune tuile.
- Chaque entrée porte `delta_bytes` : les tuiles **nouvelles** par rapport au
  niveau d'annulation précédent (comparaison de pointeurs `Arc`). La pile est
  bornée par :
  1. la profondeur préférentielle (`setUndoDepth`, défaut 200, minimum 1) ;
  2. un **budget d'octets** (défaut 512 Mio), qui oublie les états les plus
     anciens — **jamais l'état courant**.
- Les gestes continus utilisent `begin_gesture(id, …)`, `update_gesture(id, …)`
  (remplace l'entrée courante) et `end_gesture()` : un glissement de curseur ou
  un trait ne crée qu'une entrée. Une nouvelle commande distincte, une
  annulation ou un rétablissement terminent le geste.
- Les étiquettes et l'index reproduisent **exactement** la sémantique de M1
  (troncature du futur, `set_depth` sans troncature immédiate, index `-1` si
  vide), afin que le panneau d'historique et les tests de parité ne changent pas.
- Les changements qui ne sont pas des éditions (contenu de démonstration généré
  à la demande) sont propagés aux états antérieurs de la même génération de
  contenu (`DocHistory::update_states`).

## Conséquences

- Positives : annulation exacte et bon marché, aucune double implémentation des
  opérateurs, mémoire proportionnelle aux pixels réellement modifiés.
- Négatives / dette assumée : la pile n'est pas encore sérialisable telle quelle
  (le journal JSONL de reprise viendra en M6) ; en M3, seules les commandes qui
  poussaient déjà une étiquette créent un point d'annulation (même granularité
  que M1) ; le contenu des calques supprimés reste retenu tant qu'un instantané
  le référence (élagage à écrire en M4 avec les refcounts de tuiles).
- Impacts : `pixelity-app` (état d'historique, restauration), `pixelity-ffi`
  (aucun changement de surface), tests `render_session`, goldens.
- Budget : profondeur bornée, budget mémoire vérifié par tests ; l'annulation
  ne recopie jamais de tuile.

## Réversibilité

`DocHistory` est générique (`T`) : on peut y stocker demain des commandes
inverses, des deltas de tuiles ou des références au journal persistant sans
toucher les appelants. Le passage aux commandes inverses reste possible
opérateur par opérateur si un profil mémoire l'exige.

## Références

- `docs/PLAN.md` §5 (M3), §10
- `docs/ARCHITECTURE.md` §3.2
- ADR-0007 (tuiles et COW)
