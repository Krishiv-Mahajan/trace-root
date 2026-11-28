package api

import (
	"bytes"
	"context"
	"encoding/json"
	"io"
	"net/http"
	"path/filepath"
	"strings"

	corev1 "github.com/aaradhychinche-alt/WhatBreaks/gen/go/wb/core/v1"
	"google.golang.org/grpc"
	"google.golang.org/grpc/codes"
	"google.golang.org/grpc/status"
)

const maxPs04WorkbookBytes = 10 << 20 // 10 MiB

// Ps04Client defines the gRPC transport contract for PS-04 workbook demo operations.
type Ps04Client interface {
	GetPs04Dataset(ctx context.Context, req *corev1.GetPs04DatasetRequest, opts ...grpc.CallOption) (*corev1.GetPs04DatasetResponse, error)
	AnalyzePs04Change(ctx context.Context, req *corev1.AnalyzePs04ChangeRequest, opts ...grpc.CallOption) (*corev1.AnalyzePs04ChangeResponse, error)
	ImportPs04Workbook(ctx context.Context, req *corev1.ImportPs04WorkbookRequest, opts ...grpc.CallOption) (*corev1.GetPs04DatasetResponse, error)
	ResetPs04Workbook(ctx context.Context, req *corev1.ResetPs04WorkbookRequest, opts ...grpc.CallOption) (*corev1.GetPs04DatasetResponse, error)
}

type Ps04ComponentDTO struct {
	ComponentID   string `json:"component_id"`
	Name          string `json:"name"`
	Domain        string `json:"domain"`
	ComponentType string `json:"component_type"`
	Criticality   string `json:"criticality"`
	Version       string `json:"version"`
	Owner         string `json:"owner"`
}

type Ps04DependencyDTO struct {
	EdgeID       string `json:"edge_id"`
	ConsumerID   string `json:"consumer_id"`
	ProviderID   string `json:"provider_id"`
	ContractType string `json:"contract_type"`
	Strength     string `json:"strength"`
	Evidence     string `json:"evidence"`
}

type Ps04ChangeDTO struct {
	ChangeID    string `json:"change_id"`
	ComponentID string `json:"component_id"`
	ChangeType  string `json:"change_type"`
	Description string `json:"description"`
	Urgency     string `json:"urgency"`
}

type Ps04RuleDTO struct {
	Rule        string `json:"rule"`
	Description string `json:"description"`
}

type Ps04DataQualityWarningDTO struct {
	Kind      string  `json:"kind"`
	Sheet     string  `json:"sheet"`
	RecordID  string  `json:"record_id"`
	SourceRow *uint32 `json:"source_row,omitempty"`
	Message   string  `json:"message"`
}

type Ps04DatasetSummaryDTO struct {
	ComponentCount  uint32   `json:"component_count"`
	DomainCount     uint32   `json:"domain_count"`
	Domains         []string `json:"domains"`
	DependencyCount uint32   `json:"dependency_count"`
	TelemetryCount  uint32   `json:"telemetry_count"`
	ChangeCount     uint32   `json:"change_count"`
	WarningsCount   uint32   `json:"warnings_count"`
}

type Ps04DatasetResponse struct {
	WorkbookPath string                      `json:"workbook_path"`
	IsCustom     bool                        `json:"is_custom"`
	Summary      *Ps04DatasetSummaryDTO      `json:"summary,omitempty"`
	Components   []Ps04ComponentDTO          `json:"components"`
	Dependencies []Ps04DependencyDTO         `json:"dependencies"`
	Changes      []Ps04ChangeDTO             `json:"changes"`
	Rules        []Ps04RuleDTO               `json:"rules"`
	Warnings     []Ps04DataQualityWarningDTO `json:"warnings"`
}

type Ps04AnalyzeRequest struct {
	ChangeID    string `json:"change_id,omitempty"`
	ComponentID string `json:"component_id,omitempty"`
	ChangeType  string `json:"change_type,omitempty"`
}

type Ps04EdgeTelemetryDTO struct {
	EdgeID           string `json:"edge_id"`
	ObservationCount uint32 `json:"observation_count"`
	FirstTimestamp   string `json:"first_timestamp,omitempty"`
	LastTimestamp    string `json:"last_timestamp,omitempty"`
}

type Ps04PathEdgeDTO struct {
	Dependency Ps04DependencyDTO     `json:"dependency"`
	Telemetry  *Ps04EdgeTelemetryDTO `json:"telemetry,omitempty"`
}

type Ps04ExposureDTO struct {
	ComponentID    string            `json:"component_id"`
	ComponentName  string            `json:"component_name"`
	Domain         string            `json:"domain"`
	ComponentType  string            `json:"component_type"`
	Risk           string            `json:"risk"`
	Path           []string          `json:"path"`
	Hops           uint32            `json:"hops"`
	IsDirect       bool              `json:"is_direct"`
	Reason         string            `json:"reason"`
	Recommendation string            `json:"recommendation"`
	PathEdges      []Ps04PathEdgeDTO `json:"path_edges"`
}

type Ps04CriticalPathDTO struct {
	Risk               string   `json:"risk"`
	Path               []string `json:"path"`
	AffectedComponents []string `json:"affected_components"`
}

type Ps04AnalyzeSummaryDTO struct {
	TotalExposed       uint32 `json:"total_exposed"`
	DirectCount        uint32 `json:"direct_count"`
	IndirectCount      uint32 `json:"indirect_count"`
	MaxHops            uint32 `json:"max_hops"`
	HighRiskCount      uint32 `json:"high_risk_count"`
	DegradedRiskCount  uint32 `json:"degraded_risk_count"`
	UncertainRiskCount uint32 `json:"uncertain_risk_count"`
}

type Ps04AnalyzeResponse struct {
	Change        *Ps04ChangeDTO         `json:"change,omitempty"`
	RootComponent *Ps04ComponentDTO      `json:"root_component,omitempty"`
	Summary       *Ps04AnalyzeSummaryDTO `json:"summary,omitempty"`
	Exposures     []Ps04ExposureDTO      `json:"exposures"`
	CriticalPath  *Ps04CriticalPathDTO   `json:"critical_path,omitempty"`
	Rules         []Ps04RuleDTO          `json:"rules"`
	Limitations   []string               `json:"limitations"`
}

func (s *Server) handlePs04Dataset() http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if s.cfg.Ps04Client == nil {
			writeErrorResponse(w, http.StatusServiceUnavailable, "PS-04 core engine client is not configured", "CORE_UNAVAILABLE")
			return
		}
		resp, err := s.cfg.Ps04Client.GetPs04Dataset(r.Context(), &corev1.GetPs04DatasetRequest{})
		if err != nil {
			writePs04GRPCError(w, err)
			return
		}
		out := mapPs04DatasetResponse(resp)
		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		w.WriteHeader(http.StatusOK)
		_ = json.NewEncoder(w).Encode(out)
	})
}

func (s *Server) handlePs04Analyze() http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if s.cfg.Ps04Client == nil {
			writeErrorResponse(w, http.StatusServiceUnavailable, "PS-04 core engine client is not configured", "CORE_UNAVAILABLE")
			return
		}
		var req Ps04AnalyzeRequest
		if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
			writeErrorResponse(w, http.StatusBadRequest, "Invalid or malformed JSON request body", "BAD_REQUEST")
			return
		}
		if strings.TrimSpace(req.ChangeID) == "" && strings.TrimSpace(req.ComponentID) == "" {
			writeErrorResponse(w, http.StatusBadRequest, "Either change_id or component_id must be provided", "VALIDATION_ERROR")
			return
		}

		resp, err := s.cfg.Ps04Client.AnalyzePs04Change(r.Context(), &corev1.AnalyzePs04ChangeRequest{
			ChangeId:    strings.TrimSpace(req.ChangeID),
			ComponentId: strings.TrimSpace(req.ComponentID),
			ChangeType:  strings.TrimSpace(req.ChangeType),
		})
		if err != nil {
			writePs04GRPCError(w, err)
			return
		}
		out := mapPs04AnalyzeResponse(resp)
		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		w.WriteHeader(http.StatusOK)
		_ = json.NewEncoder(w).Encode(out)
	})
}

func (s *Server) handlePs04Import() http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if s.cfg.Ps04Client == nil {
			writeErrorResponse(w, http.StatusServiceUnavailable, "PS-04 core engine client is not configured", "CORE_UNAVAILABLE")
			return
		}

		defer func() {
			if r.MultipartForm != nil {
				_ = r.MultipartForm.RemoveAll()
			}
		}()

		r.Body = http.MaxBytesReader(w, r.Body, maxPs04WorkbookBytes+1024*1024)
		if err := r.ParseMultipartForm(maxPs04WorkbookBytes); err != nil {
			writeErrorResponse(w, http.StatusBadRequest, "Invalid multipart upload or workbook exceeds 10 MiB limit", "VALIDATION_ERROR")
			return
		}

		file, header, err := r.FormFile("file")
		if err != nil {
			writeErrorResponse(w, http.StatusBadRequest, "Missing workbook file in 'file' form field", "VALIDATION_ERROR")
			return
		}
		defer file.Close()

		filename := filepath.Base(strings.TrimSpace(header.Filename))
		if !strings.EqualFold(filepath.Ext(filename), ".xlsx") {
			writeErrorResponse(w, http.StatusBadRequest, "Unsupported file format: only .xlsx workbooks are supported", "VALIDATION_ERROR")
			return
		}

		limited := io.LimitReader(file, maxPs04WorkbookBytes+1)
		content, err := io.ReadAll(limited)
		if err != nil {
			writeErrorResponse(w, http.StatusBadRequest, "Failed to read uploaded workbook", "BAD_REQUEST")
			return
		}
		if len(content) == 0 {
			writeErrorResponse(w, http.StatusBadRequest, "Uploaded workbook file is empty", "VALIDATION_ERROR")
			return
		}
		if len(content) > maxPs04WorkbookBytes {
			writeErrorResponse(w, http.StatusRequestEntityTooLarge, "Workbook exceeds maximum upload size of 10 MiB", "PAYLOAD_TOO_LARGE")
			return
		}
		if len(content) < 4 || !bytes.HasPrefix(content, []byte("PK\x03\x04")) {
			writeErrorResponse(w, http.StatusBadRequest, "Invalid .xlsx file: expected a valid Office Open XML (.xlsx) archive", "VALIDATION_ERROR")
			return
		}

		resp, err := s.cfg.Ps04Client.ImportPs04Workbook(r.Context(), &corev1.ImportPs04WorkbookRequest{
			Filename: filename,
			Content:  content,
		})
		if err != nil {
			writePs04GRPCError(w, err)
			return
		}
		out := mapPs04DatasetResponse(resp)
		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		w.WriteHeader(http.StatusOK)
		_ = json.NewEncoder(w).Encode(out)
	})
}

func (s *Server) handlePs04Reset() http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if s.cfg.Ps04Client == nil {
			writeErrorResponse(w, http.StatusServiceUnavailable, "PS-04 core engine client is not configured", "CORE_UNAVAILABLE")
			return
		}
		resp, err := s.cfg.Ps04Client.ResetPs04Workbook(r.Context(), &corev1.ResetPs04WorkbookRequest{})
		if err != nil {
			writePs04GRPCError(w, err)
			return
		}
		out := mapPs04DatasetResponse(resp)
		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		w.WriteHeader(http.StatusOK)
		_ = json.NewEncoder(w).Encode(out)
	})
}

func writePs04GRPCError(w http.ResponseWriter, err error) {
	st, ok := status.FromError(err)
	if !ok {
		writeErrorResponse(w, http.StatusInternalServerError, err.Error(), "INTERNAL_ERROR")
		return
	}
	switch st.Code() {
	case codes.InvalidArgument:
		writeErrorResponse(w, http.StatusBadRequest, st.Message(), "VALIDATION_ERROR")
	case codes.NotFound:
		writeErrorResponse(w, http.StatusNotFound, st.Message(), "NOT_FOUND")
	case codes.FailedPrecondition, codes.Unavailable:
		writeErrorResponse(w, http.StatusServiceUnavailable, st.Message(), "CORE_UNAVAILABLE")
	case codes.DeadlineExceeded:
		writeErrorResponse(w, http.StatusGatewayTimeout, st.Message(), "CORE_TIMEOUT")
	default:
		writeErrorResponse(w, http.StatusInternalServerError, st.Message(), "INTERNAL_ERROR")
	}
}

func mapPs04DatasetResponse(resp *corev1.GetPs04DatasetResponse) Ps04DatasetResponse {
	var summary *Ps04DatasetSummaryDTO
	if resp.Summary != nil {
		domains := make([]string, len(resp.Summary.Domains))
		copy(domains, resp.Summary.Domains)
		summary = &Ps04DatasetSummaryDTO{
			ComponentCount:  resp.Summary.ComponentCount,
			DomainCount:     resp.Summary.DomainCount,
			Domains:         domains,
			DependencyCount: resp.Summary.DependencyCount,
			TelemetryCount:  resp.Summary.TelemetryCount,
			ChangeCount:     resp.Summary.ChangeCount,
			WarningsCount:   resp.Summary.WarningsCount,
		}
	}

	components := make([]Ps04ComponentDTO, 0, len(resp.Components))
	for _, c := range resp.Components {
		if c != nil {
			components = append(components, mapPs04Component(c))
		}
	}
	dependencies := make([]Ps04DependencyDTO, 0, len(resp.Dependencies))
	for _, d := range resp.Dependencies {
		if d != nil {
			dependencies = append(dependencies, mapPs04Dependency(d))
		}
	}
	changes := make([]Ps04ChangeDTO, 0, len(resp.Changes))
	for _, c := range resp.Changes {
		if c != nil {
			changes = append(changes, mapPs04Change(c))
		}
	}
	rules := make([]Ps04RuleDTO, 0, len(resp.Rules))
	for _, r := range resp.Rules {
		if r != nil {
			rules = append(rules, Ps04RuleDTO{Rule: r.Rule, Description: r.Description})
		}
	}
	warnings := make([]Ps04DataQualityWarningDTO, 0, len(resp.Warnings))
	for _, w := range resp.Warnings {
		if w == nil {
			continue
		}
		var rowPtr *uint32
		if w.HasSourceRow {
			v := w.SourceRow
			rowPtr = &v
		}
		warnings = append(warnings, Ps04DataQualityWarningDTO{
			Kind:      w.Kind,
			Sheet:     w.Sheet,
			RecordID:  w.RecordId,
			SourceRow: rowPtr,
			Message:   w.Message,
		})
	}

	return Ps04DatasetResponse{
		WorkbookPath: resp.WorkbookPath,
		IsCustom:     resp.IsCustom,
		Summary:      summary,
		Components:   components,
		Dependencies: dependencies,
		Changes:      changes,
		Rules:        rules,
		Warnings:     warnings,
	}
}

func mapPs04AnalyzeResponse(resp *corev1.AnalyzePs04ChangeResponse) Ps04AnalyzeResponse {
	var ch *Ps04ChangeDTO
	if resp.Change != nil {
		v := mapPs04Change(resp.Change)
		ch = &v
	}
	var root *Ps04ComponentDTO
	if resp.RootComponent != nil {
		v := mapPs04Component(resp.RootComponent)
		root = &v
	}
	var summary *Ps04AnalyzeSummaryDTO
	if resp.Summary != nil {
		summary = &Ps04AnalyzeSummaryDTO{
			TotalExposed:       resp.Summary.TotalExposed,
			DirectCount:        resp.Summary.DirectCount,
			IndirectCount:      resp.Summary.IndirectCount,
			MaxHops:            resp.Summary.MaxHops,
			HighRiskCount:      resp.Summary.HighRiskCount,
			DegradedRiskCount:  resp.Summary.DegradedRiskCount,
			UncertainRiskCount: resp.Summary.UncertainRiskCount,
		}
	}

	exposures := make([]Ps04ExposureDTO, 0, len(resp.Exposures))
	for _, e := range resp.Exposures {
		if e == nil {
			continue
		}
		path := make([]string, len(e.Path))
		copy(path, e.Path)
		edges := make([]Ps04PathEdgeDTO, 0, len(e.PathEdges))
		for _, pe := range e.PathEdges {
			if pe == nil || pe.Dependency == nil {
				continue
			}
			var tel *Ps04EdgeTelemetryDTO
			if pe.Telemetry != nil {
				tel = &Ps04EdgeTelemetryDTO{
					EdgeID:           pe.Telemetry.EdgeId,
					ObservationCount: pe.Telemetry.ObservationCount,
					FirstTimestamp:   pe.Telemetry.FirstTimestamp,
					LastTimestamp:    pe.Telemetry.LastTimestamp,
				}
			}
			edges = append(edges, Ps04PathEdgeDTO{
				Dependency: mapPs04Dependency(pe.Dependency),
				Telemetry:  tel,
			})
		}
		exposures = append(exposures, Ps04ExposureDTO{
			ComponentID:    e.ComponentId,
			ComponentName:  e.ComponentName,
			Domain:         e.Domain,
			ComponentType:  e.ComponentType,
			Risk:           e.Risk,
			Path:           path,
			Hops:           e.Hops,
			IsDirect:       e.IsDirect,
			Reason:         e.Reason,
			Recommendation: e.Recommendation,
			PathEdges:      edges,
		})
	}

	var crit *Ps04CriticalPathDTO
	if resp.CriticalPath != nil {
		cpPath := make([]string, len(resp.CriticalPath.Path))
		copy(cpPath, resp.CriticalPath.Path)
		cpAffected := make([]string, len(resp.CriticalPath.AffectedComponents))
		copy(cpAffected, resp.CriticalPath.AffectedComponents)
		crit = &Ps04CriticalPathDTO{
			Risk:               resp.CriticalPath.Risk,
			Path:               cpPath,
			AffectedComponents: cpAffected,
		}
	}

	rules := make([]Ps04RuleDTO, 0, len(resp.Rules))
	for _, r := range resp.Rules {
		if r != nil {
			rules = append(rules, Ps04RuleDTO{Rule: r.Rule, Description: r.Description})
		}
	}
	limitations := make([]string, len(resp.Limitations))
	copy(limitations, resp.Limitations)

	return Ps04AnalyzeResponse{
		Change:        ch,
		RootComponent: root,
		Summary:       summary,
		Exposures:     exposures,
		CriticalPath:  crit,
		Rules:         rules,
		Limitations:   limitations,
	}
}

func mapPs04Component(c *corev1.Ps04Component) Ps04ComponentDTO {
	return Ps04ComponentDTO{
		ComponentID:   c.ComponentId,
		Name:          c.Name,
		Domain:        c.Domain,
		ComponentType: c.ComponentType,
		Criticality:   c.Criticality,
		Version:       c.Version,
		Owner:         c.Owner,
	}
}

func mapPs04Dependency(d *corev1.Ps04Dependency) Ps04DependencyDTO {
	return Ps04DependencyDTO{
		EdgeID:       d.EdgeId,
		ConsumerID:   d.ConsumerId,
		ProviderID:   d.ProviderId,
		ContractType: d.ContractType,
		Strength:     d.Strength,
		Evidence:     d.Evidence,
	}
}

func mapPs04Change(c *corev1.Ps04Change) Ps04ChangeDTO {
	return Ps04ChangeDTO{
		ChangeID:    c.ChangeId,
		ComponentID: c.ComponentId,
		ChangeType:  c.ChangeType,
		Description: c.Description,
		Urgency:     c.Urgency,
	}
}
