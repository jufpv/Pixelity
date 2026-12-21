# ADR-0016 — Acteur de session : un propriétaire, un canal, des instantanés coalescés

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : D2 (cadrage), D4 (agents IA), revue humaine
- **Jalon** : M2

## Contexte

L'UI Flutter envoie des intentions à chaque geste : sélection d'outil, curseur de réglage,
opacité de calque, undo… Sans discipline, l'état de session serait partagé entre le thread UI,
le thread FFI et d'éventuels threads de rendu, avec des verrous sur le modèle et des
instantanés incohérents.

Contraintes M2 :

- Un seul propriétaire de l'état, sans verrou sur le document.
- Ordre des commandes garanti (un curseur puis un undo ne doivent pas s'inverser).
- Fréquence d'événements bornée : les curseurs peuvent émettre à 60 Hz et plus.
- Lecture d'instantané possible sans bloquer le propriétaire (reprise, diagnostic, tests).
- Budget : latence de commande < 16 ms de bout en bout.
- Aucun appel bloquant sur le thread UI Dart.

## Options

| Option | Avantages | Inconvénients |
|---|---|---|
| A — `Mutex<SessionState>` partagé | simple, pas de thread | contention sur le thread UI, ordre non garanti, notifications à gérer |
| B — acteur sur thread dédié + canal FIFO | ordre garanti, état non partagé, coalescing naturel | un thread par session, latence d'un aller-retour de canal |
| C — runtime asynchrone (`tokio`) | composition de tâches, timeouts | surdimensionné pour un état séquentiel, dépendance lourde |
| D — structure lock-free | pas de blocage | complexité et bugs de cohérence inacceptables pour le domaine |

## Décision

**Option B**, implémentée par `SessionActor` (`core/pixelity-app/src/actor.rs`).

Paramètres concrets :

1. **Un thread possède l'état** : thread OS nommé `pixelity-session`, qui détient
   `SessionState` (document, calques, historique, préférences). Aucun accès mutable partagé.
2. **Canal FIFO** : `mpsc::channel` typé `ActorRequest::{Apply, Export, Shutdown}`. Chaque
   `Apply` porte une commande et un canal de réponse. `dispatch` attend la réponse : il
   remonte l'erreur typée et sert de barrière pour les tests, mais il est appelé depuis un
   thread de travail FFI, **jamais** depuis le thread UI Dart.
3. **Ordre de bout en bout** : le canal FIFO ne suffit pas si Dart lance deux appels
   concurrents (le pont les exécute sur un pool de threads). `FfiSession` chaîne donc les
   commandes dans une file de `Future`s avant l'envoi ; l'acteur garantit ensuite l'ordre
   d'application.
4. **Coalescing des instantanés** : après réception d'une requête, l'acteur vide le canal avec
   `try_recv` et traite le lot entier. Les commandes sont appliquées dans l'ordre ; un seul
   `SessionEvent` est émis par lot, avec la **dernière** nature de changement (`EventKind`) et
   l'instantané final. Les réponses individuelles sont envoyées commande par commande, donc
   aucun appelant n'attend la fin du lot pour connaître son erreur.
5. **Génération croissante** : `SessionState::apply` incrémente `generation` après chaque
   commande réussie. L'événement porte la génération de l'instantané ; Flutter peut ignorer
   un événement plus ancien que son état courant.
6. **Cache d'instantané en lecture** : après chaque lot, l'instantané est publié dans
   `Arc<Mutex<SessionSnapshot>>`. `SessionActor::snapshot()` le clone sans passer par le canal :
   une lecture ne bloque pas l'acteur et ne consomme pas d'événement. Le verrou est de courte
   durée (affectation/clone), jamais tenu pendant l'application d'une commande.
7. **Arrêt propre** : `Shutdown` puis `join` du thread ; `Drop` l'appelle. Après arrêt, toute
   commande renvoie `session_closed`.

## Conséquences

- Positives : ordre et cohérence gratuits ; aucun verrou sur le modèle ; un seul événement par
  rafale de gestes ; lecture d'état non bloquante ; tests déterministes
  (`instantane_partage`, `commande_produit_un_evenement`, `latence_locale_sous_le_budget`).
- Négatives / dette assumée :
  - le coalescing est **par lot de canal**, pas encore temporel (pas de fenêtre à 60 Hz ni de
    frame dropping) ; le rendu viewport de M3 introduira sa propre cadence ;
  - l'instantané est **complet** à chaque événement : simple et sûr en M2 (quelques Ko), à
    remplacer par des deltas quand le document grossira (M3+) ;
  - pas d'annulation ni de timeout sur une commande longue en M2 ; `export` est simulé ;
  - un thread par session ouverte : acceptable pour un document à la fois, à revoir pour le
    multi-documents (M10).
- Impacts : `pixelity-app` (acteur, état, commandes), `pixelity-ffi` (le handle possède l'acteur et
  branche l'émission sur le stream Dart), `pixelity-bench` (mesure `dispatch`), budget de latence
  section 6 de `PERFORMANCE.md`.

## Réversibilité

Coût **faible à moyen** : la surface publique (`SessionHandle`, commandes typées, stream) ne
dépend pas de l'implémentation interne. Remplacer l'acteur par un `Mutex` ou un runtime async
ne touche ni Dart ni les écrans ; seuls `actor.rs` et le branchement FFI changent. Conditions de
révision : besoin de multi-documents concurrents, commandes annulables, ou coalescing temporel
imposé par le rendu.

## Références

- `core/pixelity-app/src/actor.rs`, `core/pixelity-app/src/session.rs`
- `core/pixelity-bench/src/lib.rs` (mesure de latence)
- `docs/adr/0001-pont-rust-flutter.md`
- `docs/ARCHITECTURE.md`, `docs/ARCHITECTURE.md` section 6
