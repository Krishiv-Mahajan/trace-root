package answer_test

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"

	corev1 "github.com/aaradhychinche-alt/WhatBreaks/gen/go/wb/core/v1"
	"github.com/aaradhychinche-alt/WhatBreaks/internal/answer"
)

func strPtr(s string) *string {
	return &s
}

func TestAnalyzeImpact_WithFullAnalysisIntelligence(t *testing.T) {
	targetID := &corev1.ResourceIdentity{
		Provider:     "kubernetes",
		ResourceType: "service",
		ProviderId:   "cluster-1/default/payments-db",
	}
	callerID := &corev1.ResourceIdentity{
		Provider:     "kubernetes",
		ResourceType: "service",
		ProviderId:   "cluster-1/default/checkout-svc",
	}

	mock := &mockCoreClient{
		resp: &corev1.AnalyzeImpactResponse{
			Target: targetID,
			Summary: &corev1.ImpactSummary{
				ImpactedCount: 1,
				DirectCount:   1,
				IndirectCount: 0,
				MaxDepth:      1,
			},
			ImpactedResources: []*corev1.ImpactedResource{
				{
					Resource:   callerID,
					Depth:      1,
					ImpactType: "DIRECT",
				},
			},
			Intelligence: &corev1.AnalysisIntelligence{
				Metadata: &corev1.AnalysisMetadata{
					EngineName:    "WhatBreaks Core Engine",
					EngineVersion: "0.1.0",
					SchemaVersion: "1.0.0",
				},
				Status: corev1.OutputStatus_OUTPUT_STATUS_PARTIAL,
				Summary: &corev1.OutputSummary{
					Target:              targetID,
					Status:              corev1.OutputStatus_OUTPUT_STATUS_PARTIAL,
					ImpactedCount:       1,
					DirectCount:         1,
					IndirectCount:       0,
					MaxDepth:            1,
					RiskLevel:           corev1.RiskLevel_RISK_LEVEL_HIGH,
					RiskScore:           65,
					ConfidenceLevel:     corev1.ConfidenceLevel_CONFIDENCE_LEVEL_MEDIUM,
					ConfidenceScore:     55,
					RecommendationCount: 1,
					WarningCount:        1,
				},
				Warnings: []*corev1.AssemblyWarning{
					{
						Code:    "WARN-TEST",
						Message: "Sample assembly warning",
					},
				},
				Risk: &corev1.BlastRadiusRisk{
					Target: targetID,
					Score:  65,
					Level:  corev1.RiskLevel_RISK_LEVEL_HIGH,
					SummaryFactors: []*corev1.RiskFactor{
						{RuleId: "R-OVR-MAX", Points: 65, Description: "Anchored at max component risk"},
					},
					Components: []*corev1.ComponentRisk{
						{
							Resource:   callerID,
							Depth:      1,
							ImpactType: "DIRECT",
							Score:      65,
							Level:      corev1.RiskLevel_RISK_LEVEL_HIGH,
							Factors: []*corev1.RiskFactor{
								{RuleId: "R-EXP-DIRECT", Points: 40, Description: "Direct dependency"},
							},
						},
					},
				},
				Confidence: &corev1.AnalysisConfidence{
					Target:  targetID,
					Score:   55,
					Level:   corev1.ConfidenceLevel_CONFIDENCE_LEVEL_MEDIUM,
					Summary: "Partial coverage with negative penalty",
					Factors: []*corev1.ConfidenceFactor{
						{RuleId: "C-COMP-PARTIAL", Delta: 45, Description: "Partial completeness"},
						{RuleId: "C-DIAG-WARN", Delta: -10, Description: "Warning diagnostic penalty"},
					},
				},
				Explanation: &corev1.ImpactExplanation{
					Target:         targetID,
					ChangeType:     strPtr("DELETE"),
					OverallSummary: "1 direct dependent impacted",
					Components: []*corev1.ComponentExplanation{
						{
							Resource:   callerID,
							ImpactType: "DIRECT",
							Depth:      1,
							Summary:    "Direct caller",
							Reasons: []*corev1.ExplanationReason{
								{RuleId: "EXP-DIRECT", Category: corev1.ReasonCategory_REASON_CATEGORY_EXPOSURE, Text: "Hop depth 1"},
							},
						},
					},
					Propagations: []*corev1.PropagationExplanation{
						{
							Depth:   1,
							Chain:   []*corev1.ResourceIdentity{targetID, callerID},
							Summary: "payments-db -> checkout-svc",
						},
					},
					SupportingEvidence: []*corev1.EvidenceReference{
						{
							Id:              "ev-1",
							Resolved:        true,
							Provider:        strPtr("kubernetes"),
							Collector:       strPtr("k8s-collector"),
							ObservationType: strPtr("RUNTIME_CONNECTION"),
							ObservedAt:      strPtr("2026-11-28T10:00:00Z"),
						},
						{
							Id:       "ev-missing",
							Resolved: false,
						},
					},
					UncertaintiesAndLimitations: []*corev1.UncertaintyItem{
						{RuleId: "EXP-INCOMPLETE", Source: "COMPLETENESS", Message: "Scope partial"},
					},
				},
				Recommendations: &corev1.RecommendationSet{
					Target:  targetID,
					Summary: "1 recommendation generated",
					Recommendations: []*corev1.EngineeringRecommendation{
						{
							RuleId:             "REC-ROLLBACK-HIGH-RISK",
							Category:           corev1.RecommendationCategory_RECOMMENDATION_CATEGORY_ROLLBACK,
							Priority:           corev1.RecommendationPriority_RECOMMENDATION_PRIORITY_CRITICAL,
							Title:              "Prepare rollback plan",
							Action:             "Verify snapshots before delete",
							Triggers:           []*corev1.RecommendationTrigger{{Source: "RISK", Fact: "HIGH risk"}},
							AffectedComponents: []*corev1.ResourceIdentity{callerID},
							References: &corev1.RecommendationEvidence{
								EvidenceIds:    []string{"ev-1"},
								RuleReferences: []string{"R-OVR-MAX"},
							},
							UncertaintyNote: strPtr("Partial coverage"),
						},
					},
				},
			},
		},
	}

	svc := answer.NewService(mock, nil)
	res, err := svc.AnalyzeImpact(context.Background(), answer.ImpactRequest{
		Target: &answer.ResourceIdentity{
			Provider:     "kubernetes",
			ResourceType: "service",
			ProviderID:   "cluster-1/default/payments-db",
		},
		Direction: "incoming",
		MaxDepth:  2,
	})
	if err != nil {
		t.Fatalf("AnalyzeImpact returned unexpected error: %v", err)
	}

	if res.Intelligence == nil {
		t.Fatal("expected Intelligence to be populated")
	}

	intel := res.Intelligence
	if intel.Status != "PARTIAL" {
		t.Errorf("expected status PARTIAL, got %q", intel.Status)
	}
	if intel.Metadata == nil || intel.Metadata.EngineName != "WhatBreaks Core Engine" {
		t.Errorf("unexpected metadata: %+v", intel.Metadata)
	}
	if intel.Summary == nil || intel.Summary.RiskScore != 65 || intel.Summary.ConfidenceScore != 55 {
		t.Errorf("unexpected summary: %+v", intel.Summary)
	}
	if len(intel.Warnings) != 1 || intel.Warnings[0].Code != "WARN-TEST" {
		t.Errorf("unexpected warnings: %+v", intel.Warnings)
	}

	// Verify signed negative confidence delta
	if intel.Confidence == nil || len(intel.Confidence.Factors) != 2 {
		t.Fatalf("expected 2 confidence factors, got %+v", intel.Confidence)
	}
	if intel.Confidence.Factors[1].Delta != -10 {
		t.Errorf("expected signed delta -10, got %d", intel.Confidence.Factors[1].Delta)
	}

	// Verify resolved vs unresolved evidence optional pointer semantics
	if intel.Explanation == nil || len(intel.Explanation.SupportingEvidence) != 2 {
		t.Fatalf("expected 2 supporting evidence refs, got %+v", intel.Explanation)
	}
	resolved := intel.Explanation.SupportingEvidence[0]
	unresolved := intel.Explanation.SupportingEvidence[1]
	if !resolved.Resolved || resolved.Provider == nil || *resolved.Provider != "kubernetes" {
		t.Errorf("expected resolved evidence provider 'kubernetes', got %+v", resolved)
	}
	if unresolved.Resolved || unresolved.Provider != nil || unresolved.Collector != nil {
		t.Errorf("expected unresolved evidence optional fields to be nil, got %+v", unresolved)
	}

	// Verify recommendation mapping
	if intel.Recommendations == nil || len(intel.Recommendations.Recommendations) != 1 {
		t.Fatalf("expected 1 recommendation, got %+v", intel.Recommendations)
	}
	rec := intel.Recommendations.Recommendations[0]
	if rec.Category != "ROLLBACK" || rec.Priority != "CRITICAL" {
		t.Errorf("unexpected recommendation category/priority: %s / %s", rec.Category, rec.Priority)
	}
	if rec.UncertaintyNote == nil || *rec.UncertaintyNote != "Partial coverage" {
		t.Errorf("expected uncertainty_note 'Partial coverage', got %v", rec.UncertaintyNote)
	}
}

func TestAnalyzeImpact_BackwardCompatibleWhenIntelligenceNil(t *testing.T) {
	mock := &mockCoreClient{
		resp: &corev1.AnalyzeImpactResponse{
			Target: &corev1.ResourceIdentity{
				Provider:     "kubernetes",
				ResourceType: "service",
				ProviderId:   "cluster-1/default/api",
			},
			Summary: &corev1.ImpactSummary{
				ImpactedCount: 0,
			},
			Intelligence: nil,
		},
	}

	svc := answer.NewService(mock, nil)
	res, err := svc.AnalyzeImpact(context.Background(), answer.ImpactRequest{
		Target: &answer.ResourceIdentity{
			Provider:     "kubernetes",
			ResourceType: "service",
			ProviderID:   "cluster-1/default/api",
		},
		Direction: "incoming",
		MaxDepth:  1,
	})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if res.Intelligence != nil {
		t.Fatalf("expected nil Intelligence, got %+v", res.Intelligence)
	}

	raw, err := json.Marshal(res)
	if err != nil {
		t.Fatalf("failed to marshal ImpactAnswer: %v", err)
	}
	var decoded map[string]any
	if err := json.Unmarshal(raw, &decoded); err != nil {
		t.Fatalf("failed to unmarshal JSON: %v", err)
	}
	if _, exists := decoded["intelligence"]; exists {
		t.Errorf("expected 'intelligence' key to be omitted when nil, got JSON: %s", string(raw))
	}
}

func TestAnalyzeImpact_UnknownEnumsHandledSafely(t *testing.T) {
	targetID := &corev1.ResourceIdentity{
		Provider:     "internal",
		ResourceType: "service",
		ProviderId:   "svc-a",
	}
	mock := &mockCoreClient{
		resp: &corev1.AnalyzeImpactResponse{
			Target:  targetID,
			Summary: &corev1.ImpactSummary{},
			Intelligence: &corev1.AnalysisIntelligence{
				Status: corev1.OutputStatus(99),
				Risk: &corev1.BlastRadiusRisk{
					Target: targetID,
					Level:  corev1.RiskLevel_RISK_LEVEL_UNSPECIFIED,
				},
				Confidence: &corev1.AnalysisConfidence{
					Target: targetID,
					Level:  corev1.ConfidenceLevel(77),
				},
			},
		},
	}

	svc := answer.NewService(mock, nil)
	res, err := svc.AnalyzeImpact(context.Background(), answer.ImpactRequest{
		Target: &answer.ResourceIdentity{
			Provider:     "internal",
			ResourceType: "service",
			ProviderID:   "svc-a",
		},
		Direction: "incoming",
		MaxDepth:  1,
	})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}

	if res.Intelligence.Status != "UNKNOWN(99)" {
		t.Errorf("expected UNKNOWN(99), got %q", res.Intelligence.Status)
	}
	if res.Intelligence.Risk.Level != "UNSPECIFIED" {
		t.Errorf("expected UNSPECIFIED, got %q", res.Intelligence.Risk.Level)
	}
	if res.Intelligence.Confidence.Level != "UNKNOWN(77)" {
		t.Errorf("expected UNKNOWN(77), got %q", res.Intelligence.Confidence.Level)
	}
}

func TestHandler_ServesIntelligenceInRESTResponse(t *testing.T) {
	targetID := &corev1.ResourceIdentity{
		Provider:     "internal",
		ResourceType: "service",
		ProviderId:   "svc-rest",
	}
	mock := &mockCoreClient{
		resp: &corev1.AnalyzeImpactResponse{
			Target:  targetID,
			Summary: &corev1.ImpactSummary{ImpactedCount: 0},
			Intelligence: &corev1.AnalysisIntelligence{
				Status: corev1.OutputStatus_OUTPUT_STATUS_COMPLETE,
				Summary: &corev1.OutputSummary{
					Target:          targetID,
					Status:          corev1.OutputStatus_OUTPUT_STATUS_COMPLETE,
					RiskLevel:       corev1.RiskLevel_RISK_LEVEL_LOW,
					RiskScore:       0,
					ConfidenceLevel: corev1.ConfidenceLevel_CONFIDENCE_LEVEL_HIGH,
					ConfidenceScore: 100,
				},
			},
		},
	}

	svc := answer.NewService(mock, nil)
	h := answer.NewHandler(svc)

	body := `{"target":{"provider":"internal","resource_type":"service","provider_id":"svc-rest"},"direction":"incoming","max_depth":1}`
	req := httptest.NewRequest(http.MethodPost, "/api/v1/impact", bytes.NewBufferString(body))
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()

	h.ServeHTTP(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("expected 200 OK, got %d: %s", rec.Code, rec.Body.String())
	}

	var resp answer.ImpactAnswer
	if err := json.Unmarshal(rec.Body.Bytes(), &resp); err != nil {
		t.Fatalf("failed to decode REST response: %v", err)
	}
	if resp.Intelligence == nil || resp.Intelligence.Status != "COMPLETE" {
		t.Fatalf("expected Intelligence.Status == COMPLETE in REST JSON, got %+v", resp.Intelligence)
	}
	if resp.Intelligence.Summary == nil || resp.Intelligence.Summary.ConfidenceScore != 100 {
		t.Fatalf("expected ConfidenceScore 100 in REST JSON, got %+v", resp.Intelligence.Summary)
	}
}
