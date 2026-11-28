package api

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"

	corev1 "github.com/aaradhychinche-alt/WhatBreaks/gen/go/wb/core/v1"
	"google.golang.org/grpc"
	"google.golang.org/grpc/codes"
	"google.golang.org/grpc/status"
)

type mockPs04Client struct {
	datasetResp *corev1.GetPs04DatasetResponse
	datasetErr  error
	analyzeResp *corev1.AnalyzePs04ChangeResponse
	analyzeErr  error
	lastReq     *corev1.AnalyzePs04ChangeRequest
}

func (m *mockPs04Client) GetPs04Dataset(ctx context.Context, req *corev1.GetPs04DatasetRequest, opts ...grpc.CallOption) (*corev1.GetPs04DatasetResponse, error) {
	if m.datasetErr != nil {
		return nil, m.datasetErr
	}
	return m.datasetResp, nil
}

func (m *mockPs04Client) AnalyzePs04Change(ctx context.Context, req *corev1.AnalyzePs04ChangeRequest, opts ...grpc.CallOption) (*corev1.AnalyzePs04ChangeResponse, error) {
	m.lastReq = req
	if m.analyzeErr != nil {
		return nil, m.analyzeErr
	}
	return m.analyzeResp, nil
}

func TestPs04Endpoints_DatasetAndAnalyze(t *testing.T) {
	mock := &mockPs04Client{
		datasetResp: &corev1.GetPs04DatasetResponse{
			WorkbookPath: "data/PS04_Before_It_Breaks.xlsx",
			Summary: &corev1.Ps04DatasetSummary{
				ComponentCount:  60,
				DomainCount:     6,
				Domains:         []string{"Billing", "Commerce"},
				DependencyCount: 107,
				TelemetryCount:  600,
				ChangeCount:     36,
			},
			Components: []*corev1.Ps04Component{
				{ComponentId: "S005", Name: "Payments", Domain: "Billing"},
			},
			Changes: []*corev1.Ps04Change{
				{ChangeId: "CH001", ComponentId: "S005", ChangeType: "Unavailable"},
			},
		},
		analyzeResp: &corev1.AnalyzePs04ChangeResponse{
			Change: &corev1.Ps04Change{ChangeId: "CH001", ComponentId: "S005", ChangeType: "Unavailable"},
			Summary: &corev1.Ps04AnalyzeSummary{
				TotalExposed:  2,
				DirectCount:   1,
				IndirectCount: 1,
				MaxHops:       2,
				HighRiskCount: 2,
			},
			Exposures: []*corev1.Ps04Exposure{
				{ComponentId: "S005", Risk: "High", Hops: 0, IsDirect: false},
				{ComponentId: "S002", Risk: "High", Hops: 1, IsDirect: true, Path: []string{"L004"}},
			},
		},
	}

	cfg := DefaultConfig()
	cfg.IsTest = true
	cfg.Ps04Client = mock
	srv := NewServer(cfg)

	// 1. GET /api/v1/ps04/dataset
	req := httptest.NewRequest(http.MethodGet, "/api/v1/ps04/dataset", nil)
	rec := httptest.NewRecorder()
	srv.Handler().ServeHTTP(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("expected 200 OK, got %d: %s", rec.Code, rec.Body.String())
	}
	var ds Ps04DatasetResponse
	if err := json.Unmarshal(rec.Body.Bytes(), &ds); err != nil {
		t.Fatalf("decode dataset: %v", err)
	}
	if ds.Summary == nil || ds.Summary.ComponentCount != 60 {
		t.Fatalf("unexpected dataset summary: %+v", ds.Summary)
	}

	// 2. POST /api/v1/ps04/analyze
	body := `{"change_id":"CH001"}`
	req2 := httptest.NewRequest(http.MethodPost, "/api/v1/ps04/analyze", bytes.NewBufferString(body))
	req2.Header.Set("Content-Type", "application/json")
	rec2 := httptest.NewRecorder()
	srv.Handler().ServeHTTP(rec2, req2)
	if rec2.Code != http.StatusOK {
		t.Fatalf("expected 200 OK, got %d: %s", rec2.Code, rec2.Body.String())
	}
	var an Ps04AnalyzeResponse
	if err := json.Unmarshal(rec2.Body.Bytes(), &an); err != nil {
		t.Fatalf("decode analyze: %v", err)
	}
	if an.Summary == nil || an.Summary.DirectCount != 1 || an.Summary.IndirectCount != 1 {
		t.Fatalf("unexpected analyze summary: %+v", an.Summary)
	}
}

func TestPs04Endpoints_ErrorHandling(t *testing.T) {
	cfg := DefaultConfig()
	cfg.IsTest = true
	cfg.Ps04Client = nil
	srv := NewServer(cfg)

	rec := httptest.NewRecorder()
	srv.Handler().ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/api/v1/ps04/dataset", nil))
	if rec.Code != http.StatusServiceUnavailable {
		t.Fatalf("expected 503 when Ps04Client nil, got %d", rec.Code)
	}

	mock := &mockPs04Client{
		analyzeErr: status.Error(codes.NotFound, "unknown change"),
	}
	cfg.Ps04Client = mock
	srv2 := NewServer(cfg)

	recBad := httptest.NewRecorder()
	srv2.Handler().ServeHTTP(recBad, httptest.NewRequest(http.MethodPost, "/api/v1/ps04/analyze", bytes.NewBufferString(`{}`)))
	if recBad.Code != http.StatusBadRequest {
		t.Fatalf("expected 400 for empty payload, got %d", recBad.Code)
	}

	recNotFound := httptest.NewRecorder()
	srv2.Handler().ServeHTTP(recNotFound, httptest.NewRequest(http.MethodPost, "/api/v1/ps04/analyze", bytes.NewBufferString(`{"change_id":"CH999"}`)))
	if recNotFound.Code != http.StatusNotFound {
		t.Fatalf("expected 404 for unknown change_id, got %d", recNotFound.Code)
	}
}
