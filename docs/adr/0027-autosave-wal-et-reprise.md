# ADR-0027 — Autosave WAL, port `DocumentJournal` et reprise après crash

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, entrées/sorties, session
- **Jalon** : M6

## Contexte

`docs/PLAN.md` §5 (M6) demande « autosave et reprise après crash (journal
WAL) ». `docs/FEATURES.md` porte `DOC-04` (autosave et reprise après crash,
priorité V1) et `DOC-03` (enregistrement natif `.imgn`). L'architecture §8.1
mentionne un journal séparé ; l'ADR-0017 avait déjà signalé que la pile
d'historique n'était pas sérialisable en M5.

Les contrats de base M6 existent : `imagin_app::ports::DocumentJournal` (trait
`Send`, méthode `record(&mut self, generation: u64, archive: &SessionArchive)
-> PortResult<()>`), appelé par l'acteur, et `imagin_io::WalJournal` exposant
`new(path)`, `path`, `append(generation, archive)`, `append_bytes`,
`recover_last`, `recover_archive` et `reset`, ainsi que l'implémentation du
port `DocumentJournal`. `imagin_io::imgn` fournit déjà l'encodage et le
décodage d'archives `.imgn` (ADR-0026).

Contraintes :

- l'état à sauvegarder est un **instantané documentaire complet**
  (`SessionArchive`) : document, calques, contenu, masques, réglages,
  contrôles, recadrage, sélection, profil ; la pile d'historique et les
  préférences d'interface ne sont pas journalisées ;
- `imagin-app` reste pur (aucune dépendance au système de fichiers) : le
  journal est un **port** implémenté dans `imagin-io` ;
- la session ne doit jamais planter ni refuser une édition à cause d'un journal
  absent, non configuré ou corrompu ; une queue de journal tronquée par un
  crash doit être tolérée ;
- l'acteur de session possède l'état et traite les commandes par lots
  coalescés (ADR-0016) : le journal doit être mis à jour sur son thread, sans
  concurrence sur l'état ;
- le budget de performance et la taille APK ne doivent pas introduire de base
  externe ni de crate non permissive ; la configuration se fait via l'acteur,
  et le pont FFI expose `set_storage_dir` / `recover_autosave` (ADR-0028).

Options : journal de commandes rejouées, instantanés complets append-only,
combinaison snapshot périodique + deltas, ou base embarquée.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Journal de commandes (JSONL) rejoué à la reprise | très compact en écriture | chaque commande doit être sérialisable et rejouable sur un état initial déterministe, sensible aux évolutions de schéma, aux gestes/undo et aux contenus générés, rejeu lent et fragile | élevé |
| B — Instantanés complets `.imgn` append-only, trames vérifiées par CRC32 | reprise exacte et triviale (dernière archive valide), aucune logique de rejeu, réutilise `SessionArchive`/`.imgn`, tolère une queue tronquée, implémentation simple | coût CPU/I/O de compresser l'archive complète à chaque lot édité, fichier qui grossit jusqu'à l'enregistrement explicite | moyen (coût) |
| C — Snapshot périodique + deltas de tuiles/contrôles | coût d'écriture réduit | conception et format plus complexes, cohérence des deltas, tests de reconstruction, à écrire plus tard | moyen |
| D — Base embarquée (SQLite/RocksDB) | transactions, requêtes, compaction | dépendance native lourde pour Android, taille APK, `unsafe`/FFI, licence et portabilité | élevé |

## Décision

**Option B** : un journal WAL append-only de trames autoverrouillées, chacune
portant une archive `.imgn` complète, isolé derrière le port
`DocumentJournal`.

### Port `DocumentJournal` et acteur

- `imagin-app::ports::DocumentJournal` reste le seul point de couplage :
  `record(generation, archive)` enregistre une archive complète au numéro de
  génération de session. `imagin-io::WalJournal` l'implémente en encodant
  l'archive avec `imgn::write_archive` puis en ajoutant une trame.
- L'acteur reçoit sa configuration par la commande **`SetJournal`**
  (`Option<Box<dyn DocumentJournal>>` / journal désactivé si `None` ou si le
  port est absent). `SetJournal` n'est pas une édition : elle ne touche ni au
  document, ni à l'historique, ni au rendu ; elle peut être appelée avant ou
  après l'ouverture d'un document.
- **Après chaque lot de commandes appliqué avec succès**, si un journal est
  configuré et que le lot contient au moins une édition documentaire
  (document, calques, contenu, sélection, recadrage, réglages, contrôles,
  historique, profil), l'acteur construit le `SessionArchive` courant et
  appelle `record(generation_courante, archive)`. Les lots purement
  d'interface (outil, vue, préférences), les commandes refusées et les lots
  sans changement ne déclenchent aucune écriture. Un lot coalescé produit donc
  au plus une trame (une seule archive reflétant l'état final du lot).
- L'échec d'une écriture de journal n'annule jamais la commande ni n'empêche
  l'émission de l'instantané : l'erreur est consignée et la trame suivante
  retente ; une session sans journal continue de fonctionner normalement.
- **Reset** : après un enregistrement explicite réussi (fichier `.imgn`
  écrit ou partagé via SAF), l'acteur vide le journal (`reset`/troncature ou
  suppression du fichier). Une reprise ne propose donc pas un état déjà
  enregistré. `SetJournal(None)` ou un changement de répertoire ferme le
  journal courant sans effacer le fichier existant.

### Format des trames WAL (`WalJournal`)

- Le fichier journal est append-only. Chaque trame est encodée en little-endian
  avec l'en-tête fixe suivant, suivi de la charge utile :

  | Champ | Taille | Rôle |
  |---|---|---|
  | magie | 8 octets | constante ASCII `IMGNLOG1` identifiant le format de trame |
  | génération | `u64` | génération de session au moment de l'écriture |
  | longueur | `u64` | longueur en octets de la charge utile |
  | CRC32 | `u32` | CRC-32 (IEEE, `crc32fast`) de la charge utile |
  | charge utile | `longueur` octets | archive `.imgn` complète (`write_archive`) |

- `append` écrit une trame complète (`append_bytes` permet d'écrire une charge
  utile arbitraire pour les tests), vide le tampon et force la persistance
  (`flush`/`sync_data`) avant de rendre la main, afin qu'une trame complète
  survive à un crash. Les erreurs d'E/S sont retournées en `IoError`.
- **Reprise** : `recover_last` relit le fichier séquentiellement depuis le
  début, valide pour chaque trame la magie, les bornes de longueur, la
  présence complète de la charge utile et le CRC32, puis s'arrête à la
  première trame invalide. Une **queue tronquée ou corrompue** (crash en
  cours d'écriture, octets parasites) est ignorée sans erreur fatale : la
  dernière trame complète et valide est retournée (`(génération, octets)`).
  `recover_archive` décode ensuite cette charge utile avec
  `imgn::read_archive` ; si la charge utile CRC-valide n'est pas une archive
  décodable (cas anormal), la trame est ignorée et la précédente valide est
  retenue. Un journal vide ou absent retourne `None`.
- `reset` tronque le journal après un enregistrement explicite ; l'écriture
  suivante repart d'un fichier vide (ou réécrit proprement après la dernière
  trame valide si une queue corrompue existait). `WalJournal` ne conserve
  aucun état en mémoire de l'archive, seulement le chemin du fichier.

### Branchement FFI et Dart

- `imagin-ffi` expose `set_storage_dir(directory)` (configuration du
  répertoire de stockage) et `recover_autosave()` (reprise de la dernière
  archive valide). `set_storage_dir` crée le répertoire si nécessaire, construit
  un `WalJournal` sur le fichier `<directory>/imgn.wal` et envoie `SetJournal`
  à l'acteur ; Android fournit `filesDir/autosave` comme répertoire (ADR-0028).
  Appeler `set_storage_dir` avec un répertoire vide ou invalide désactive le
  journal sans erreur bloquante.
- `recover_autosave` lit la dernière archive valide via le journal, restaure
  le `SessionArchive` dans la session (document, calques, contenu, sélection,
  réglages, contrôles, recadrage, profil) avec un historique neuf, publie un
  nouvel instantané et retourne `true` ; s'il n'y a rien à reprendre ou si le
  journal est absent/illisible, retourne `false` sans modifier l'état courant.
- Le contrat Dart M6 expose `configureStorage(directory)` (qui appelle
  `set_storage_dir`) et `recoverAutosave()` (qui appelle `recover_autosave`),
  en plus de `exportDocumentFile`, `saveNativeDocument` et `openDocumentBytes`
  (ADR-0028). `MockSession` reste un double sans WAL persistant.

## Conséquences

- Positives :
  - reprise après crash exacte : la dernière trame CRC-valide restaure tout
    l'état documentaire sans rejeu de commandes ;
  - simplicité forte : un seul format de charge utile (`.imgn`), une seule
    logique de sérialisation, testable par corruption/troncature de fichier ;
  - tolérance aux crashes en cours d'écriture grâce à la trame longueur + CRC
    et à l'ignorance de la queue corrompue ;
  - port `DocumentJournal` propre : `imagin-app` reste sans I/O, `imagin-io`
    porte le disque, les tests peuvent injecter un journal en mémoire ;
  - pas de dépendance native, licences `crc32fast` (MIT/Apache-2.0) et `zip`
    déjà compatible `cargo deny`.
- Négatives / dette assumée :
  - **coût élevé** : chaque lot édité encode et compresse une archive `.imgn`
    complète (et la synchronise sur disque) ; sur un document 12 MP ou pendant
    un geste continu fragmenté en lots, cela peut peser sur le thread de
    session et sur la durée de vie de la batterie/flash ; l'optimisation par
    **deltas de tuiles/contrôles**, le regroupement temporel ou un thread
    d'E/S dédié sont **différés** (option C, hors M6) ;
  - le fichier WAL grossit jusqu'à l'enregistrement explicite ou un reset ; il
    n'y a pas encore de snapshot périodique ni de compaction ;
  - le journal ne sérialise pas l'historique undo/redo : après reprise, la
    pile d'historique est neuve ;
  - une écriture synchrone sur le thread de session peut introduire de la
    latence sur les gros documents : à mesurer et à déporter ultérieurement ;
  - `recover_autosave` écrase l'état courant sans demande de confirmation
    (l'interface doit poser la question avant d'appeler) ;
  - le seuil générique « toutes les 60 s ou 50 commandes » de
    `docs/ARCHITECTURE.md` §8.1 n'est pas appliqué en M6 : la durabilité
    immédiate par lot est préférée, au prix du coût ci-dessus.
- Impacts : `imagin-app` (`ports.rs`, `actor.rs`, `command.rs`, `archive.rs`),
  `imagin-io` (`wal.rs`, `imgn.rs`), `imagin-ffi`
  (`set_storage_dir`/`recover_autosave`), Dart (`configureStorage`,
  `recoverAutosave`), tests de trames (CRC, troncature, queue corrompue,
  reset, reprise), budget d'écriture et tests de non-régression de session.

## Réversibilité

Coût **faible à moyen**. Le port `DocumentJournal` isole le format et le
stockage ; l'acteur ne connaît qu'un trait. On peut :

- remplacer le contenu des trames par des deltas de tuiles/contrôles
  (option C) ou un instantané périodique + journal de deltas, en changeant
  `WalJournal` et une nouvelle constante de magie (`IMGNLOG2`) avec lecture
  de l'ancien format ;
- déporter les écritures sur un thread d'E/S ou les regrouper par intervalle
  (60 s / 50 commandes) sans changer `DocumentJournal` ;
- changer le répertoire/fichier de journal ou ajouter une rotation/compaction
  via `SetJournal` ;
- revenir à un simple journal en mémoire dans les tests ou désactiver
  l'autosave par configuration.

Conditions de révision : latence perceptible ou budget de batterie dépassé à
cause des écritures complètes, WAL devenu volumineux sur appareil réel, besoin
de reprendre l'historique undo/redo, ou ouverture multi-documents
(`DOC-07`). Le retour en arrière consiste à désactiver `SetJournal` ou à
remplacer l'implémentation du port sans migration : les fichiers WAL sont
jetables et ne sont jamais la source de vérité d'un document enregistré.

## Références

- `docs/PLAN.md` §5 (M6), §6 (budgets), §10
- `docs/ARCHITECTURE.md` §3.2 (historique JSONL différé), §4 (ports), §5
  (acteur et lots), §8.1 (autosave)
- `docs/FEATURES.md` `DOC-03`, `DOC-04`, `DOC-07`
- `core/imagin-app/src/ports.rs` (`DocumentJournal`),
  `core/imagin-app/src/archive.rs`, `core/imagin-io/src/wal.rs`,
  `core/imagin-io/src/imgn.rs`
- ADR-0016 (acteur et coalescing), ADR-0017 (instantanés COW), ADR-0026
  (format `.imgn`), ADR-0028 (stockage Android et FFI)
- `docs/clean-room/JOURNAL-M6.md`
