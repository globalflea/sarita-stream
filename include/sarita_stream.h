/*
 * Copyright (c) 2026 the Sarita project authors
 *
 * Sarita Stream C API
 *
 * High-performance, memory-safe Production Rule Engine and Complex Event
 * Processing (CEP) engine written in Rust 2024.
 */

#ifndef SARITA_STREAM_H
#define SARITA_STREAM_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * Standard status codes returned by Sarita Stream FFI functions.
 */
typedef enum SaritaErrorCode {
    SARITA_OK = 0,
    SARITA_ERR_NULL_PTR = 1,
    SARITA_ERR_INVALID_UTF8 = 2,
    SARITA_ERR_PARSE = 3,
    SARITA_ERR_EXECUTION = 4,
    SARITA_ERR_NOT_FOUND = 5,
    SARITA_ERR_PANIC = 6
} SaritaErrorCode;

/**
 * Opaque handle to a RuleEngine instance.
 */
typedef struct SaritaEngine SaritaEngine;

/**
 * Opaque handle to a compiled KnowledgeBase ruleset catalog.
 */
typedef struct SaritaKnowledgeBase SaritaKnowledgeBase;

/**
 * Opaque handle to a working memory DataContext containing facts.
 */
typedef struct SaritaContext SaritaContext;

/* ========================================================================= */
/* Error Handling Functions                                                  */
/* ========================================================================= */

/**
 * Copies the thread-local error message into caller-provided buffer.
 * Returns bytes copied (including null-terminator), or 0 if no error.
 */
size_t sarita_last_error_message(char* buf, size_t max_len);

/**
 * Clears the thread-local error message for the current thread.
 */
void sarita_clear_error(void);

/* ========================================================================= */
/* Knowledge Base Functions                                                  */
/* ========================================================================= */

/**
 * Allocates a new, empty KnowledgeBase. Must be freed with sarita_kb_free.
 */
SaritaKnowledgeBase* sarita_kb_new(void);

/**
 * Destroys a KnowledgeBase allocated by sarita_kb_new.
 */
void sarita_kb_free(SaritaKnowledgeBase* kb);

/**
 * Parses and compiles a GRL script into the specified KnowledgeBase.
 */
SaritaErrorCode sarita_kb_load_grl(SaritaKnowledgeBase* kb, const char* script);

/**
 * Returns the count of rules loaded in the KnowledgeBase.
 */
size_t sarita_kb_rule_count(const SaritaKnowledgeBase* kb);

/* ========================================================================= */
/* Data Context & Fact Functions                                             */
/* ========================================================================= */

/**
 * Allocates a new, empty DataContext. Must be freed with sarita_context_free.
 */
SaritaContext* sarita_context_new(void);

/**
 * Destroys a DataContext allocated by sarita_context_new.
 */
void sarita_context_free(SaritaContext* ctx);

/**
 * Frees a string returned by sarita_context_get_string or sarita_context_get_json.
 */
void sarita_string_free(char* ptr);

/* Context Setters */
SaritaErrorCode sarita_context_set_bool(SaritaContext* ctx, const char* key, bool val);
SaritaErrorCode sarita_context_set_int(SaritaContext* ctx, const char* key, int64_t val);
SaritaErrorCode sarita_context_set_real(SaritaContext* ctx, const char* key, double val);
SaritaErrorCode sarita_context_set_string(SaritaContext* ctx, const char* key, const char* val);
SaritaErrorCode sarita_context_set_json(SaritaContext* ctx, const char* key, const char* json_str);

/* Context Getters */
SaritaErrorCode sarita_context_get_bool(const SaritaContext* ctx, const char* key, bool* out_val);
SaritaErrorCode sarita_context_get_int(const SaritaContext* ctx, const char* key, int64_t* out_val);
SaritaErrorCode sarita_context_get_real(const SaritaContext* ctx, const char* key, double* out_val);
SaritaErrorCode sarita_context_get_string(const SaritaContext* ctx, const char* key, char** out_str);
SaritaErrorCode sarita_context_get_json(const SaritaContext* ctx, const char* key, char** out_json);

/* ========================================================================= */
/* Engine & Inference Execution Functions                                    */
/* ========================================================================= */

/**
 * Allocates a new RuleEngine. Must be freed with sarita_engine_free.
 */
SaritaEngine* sarita_engine_new(void);

/**
 * Destroys a RuleEngine allocated by sarita_engine_new.
 */
void sarita_engine_free(SaritaEngine* engine);

/**
 * Evaluates rules from `kb` against facts in `ctx` using forward-chaining RETE.
 */
SaritaErrorCode sarita_engine_execute(
    SaritaEngine* engine,
    const SaritaKnowledgeBase* kb,
    SaritaContext* ctx
);

/**
 * Allocates a new RuleEngine with a custom maximum cycle limit.
 */
SaritaEngine* sarita_engine_new_with_max_cycles(uint64_t max_cycles);


#ifdef __cplusplus
}
#endif

#endif /* SARITA_STREAM_H */
