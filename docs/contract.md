# PS-04 impact contract

The topology stores each dependency in workbook direction, `consumer_id → provider_id`. Exposure starts at the changed provider and walks to consumers (R1). At hop one, `Unavailable` follows every edge and an incompatible change follows only a matching contract (R2). From hop two onward, every contract type is eligible (R3). See the [PS-04 assumptions](../README.md#ps-04-workbook-and-our-assumptions) for the schema mapping and risk order.

## JSON result

Return one object per exposed component, including the changed component. Use workbook IDs as strings. Sort the objects by `component_id` for reproducible JSON, CSV, and benchmark comparisons.

```json
{
  "component_id": "S002",
  "risk": "High",
  "path": ["L004"],
  "hops": 1,
  "reason": "R1–R2: S002 relies on S005 through an eligible API edge. R4–R5: the Hard, Confirmed edge supports High exposure.",
  "recommendation": "Exercise S002's API calls with S005 unavailable and verify its fallback behavior.",
  "confidence": null
}
```

| Field | Meaning |
| --- | --- |
| `component_id` | Exact component ID from `Components`. |
| `risk` | `High`, `Degraded`, or `Uncertain`. R4 assigns edge exposure. R5 uses the weakest edge on a path and the strongest eligible path to a component. The changed component is `High` (R5) with `path: []` and `hops: 0`. |
| `path` | One list of workbook `edge_id` values, ordered from the changed component out to the affected component in impact traversal order. For each edge, the current component is its provider and the next is its consumer. Break equal-risk ties by fewer hops, then lexicographic edge-ID sequence. |
| `hops` | Number of edges in the selected path. |
| `reason` | Human-readable justification that names the applicable rule IDs and the facts that support the label. |
| `recommendation` | A concrete mitigation or pre-change test tied to the component and selected path. |
| `confidence` | A number between 0 and 1 when a confidence model is available, otherwise `null`. It describes evidence support and stays separate from risk. Longer paths can reduce confidence without changing R4–R5 risk. |

An unknown change target or a missing change type is an input error. A known target with no qualifying dependents produces a root-only result. Blank strength or evidence means unknown and yields `Uncertain` for an eligible edge. A blank contract type is eligible for `Unavailable` or after hop one. At the first hop of an incompatible change, an explicit match is required. All exposures are simulations (R6).

## Workbook adapter

The adapter imports `Components`, `Dependencies`, `Telemetry`, `Changes`, and `Rules` by header. `Readme` is workbook documentation. Required row IDs and references must be present and valid. Other blank fields preserve unknown values. Dependency and telemetry rows retain their separate identities. Telemetry is imported as observations with its original local timestamps and does not create graph edges in this feature.
