# Feuille de route · Roadmap

[Français](#français) | [English](#english)

## Français

Relier les données terrain, les états du StateScheduler et les consommations mesurées pour analyser la performance énergétique par état de fonctionnement.

| Phase | Développement |
| --- | --- |
| 1 | Créer une abstraction commune pour configurer chaque mapping d’acquisition en lecture périodique (polling) ou en mode événementiel, via les abonnements OPC UA ou les notifications BACnet COV. |
| 2 | Associer les périmètres énergétiques aux instances du StateScheduler. |
| 3 | Calculer les KPI énergétiques par état de fonctionnement. |

## English

Connect field data, StateScheduler states and measured energy consumption to analyze energy performance by operating state.

| Phase | Planned work |
| --- | --- |
| 1 | Create a common abstraction for configuring each acquisition mapping in polling or event-driven mode, using OPC UA subscriptions or BACnet COV notifications. |
| 2 | Associate energy scopes with StateScheduler instances. |
| 3 | Calculate energy KPIs by operating state. |
