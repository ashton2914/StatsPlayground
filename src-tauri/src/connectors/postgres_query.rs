use std::collections::BTreeSet;
use std::ops::ControlFlow;

use postgres::types::{ToSql, Type};
use sqlparser::ast::{
    Expr, Query, Select, SetExpr, Statement, Value, ValueWithSpan, Visit, Visitor,
};
use sqlparser::dialect::PostgreSqlDialect;
use sqlparser::parser::Parser;

use crate::diagnostic_log::FailureDetail;
use crate::models::data_link::{
    DataLinkError, DataLinkErrorCategory, PostgresParameterType, PostgresQueryDefinition,
    PostgresQueryParameter,
};

fn invalid(message: impl Into<String>) -> DataLinkError {
    let message = message.into();
    let reason = match message.as_str() {
        "Invalid PostgreSQL query syntax" => "invalid_sql_syntax",
        "Exactly one read-only result-producing PostgreSQL query is required" => {
            "read_only_query_required"
        }
        "Unsupported PostgreSQL query version or query size" => "unsupported_query_version_or_size",
        _ => "invalid_query_or_parameters",
    };
    DataLinkError::new(DataLinkErrorCategory::Query, message)
        .with_diagnostic(FailureDetail::at("validate_query", reason))
}

pub fn validate_query(
    query: &PostgresQueryDefinition,
) -> Result<PostgresQueryDefinition, DataLinkError> {
    if query.version != 1 || query.sql.len() > 262_144 || query.parameters.len() > 1_000 {
        return Err(invalid(
            "Unsupported PostgreSQL query version or query size",
        ));
    }
    let statements = Parser::parse_sql(&PostgreSqlDialect {}, &query.sql)
        .map_err(|_| invalid("Invalid PostgreSQL query syntax"))?;
    if statements.len() != 1 || !matches!(&statements[0], Statement::Query(_)) {
        return Err(invalid(
            "Exactly one read-only result-producing PostgreSQL query is required",
        ));
    }
    let mut validator = ReadOnlyQuery {
        placeholders: BTreeSet::new(),
    };
    if let ControlFlow::Break(reason) = statements.visit(&mut validator) {
        return Err(invalid(reason));
    }
    if validator.placeholders != (1..=query.parameters.len()).collect() {
        return Err(invalid(
            "Query parameters must exactly match contiguous placeholders $1 through $N",
        ));
    }
    bind_parameters(&query.parameters)?;
    Ok(PostgresQueryDefinition {
        sql: statements[0].to_string(),
        ..query.clone()
    })
}

struct ReadOnlyQuery {
    placeholders: BTreeSet<usize>,
}

fn read_only_body(body: &SetExpr) -> bool {
    match body {
        SetExpr::Select(_) | SetExpr::Query(_) | SetExpr::Values(_) => true,
        SetExpr::SetOperation { left, right, .. } => read_only_body(left) && read_only_body(right),
        _ => false,
    }
}

impl Visitor for ReadOnlyQuery {
    type Break = &'static str;

    fn pre_visit_statement(&mut self, statement: &Statement) -> ControlFlow<Self::Break> {
        if !matches!(statement, Statement::Query(_)) {
            return ControlFlow::Break("Mutating PostgreSQL statements are not allowed");
        }
        ControlFlow::Continue(())
    }

    fn pre_visit_query(&mut self, query: &Query) -> ControlFlow<Self::Break> {
        if !read_only_body(&query.body)
            || !query.locks.is_empty()
            || query.for_clause.is_some()
            || query.settings.is_some()
            || query.format_clause.is_some()
            || !query.pipe_operators.is_empty()
        {
            return ControlFlow::Break(
                "Only read-only PostgreSQL queries without locking are allowed",
            );
        }
        ControlFlow::Continue(())
    }

    fn pre_visit_select(&mut self, select: &Select) -> ControlFlow<Self::Break> {
        if select.into.is_some() {
            return ControlFlow::Break("SELECT INTO is not allowed");
        }
        ControlFlow::Continue(())
    }

    fn pre_visit_expr(&mut self, expr: &Expr) -> ControlFlow<Self::Break> {
        if let Expr::Function(function) = expr {
            let name = function.name.to_string().replace('"', "").to_lowercase();
            let name = name.rsplit('.').next().unwrap_or(&name);
            if matches!(
                name,
                "set_config" | "nextval" | "setval" | "lo_import" | "lo_export" | "dblink_exec"
            ) || name.starts_with("pg_advisory_")
            {
                return ControlFlow::Break("State-changing PostgreSQL functions are not allowed");
            }
        }
        ControlFlow::Continue(())
    }

    fn pre_visit_value(&mut self, value: &ValueWithSpan) -> ControlFlow<Self::Break> {
        if let Value::Placeholder(placeholder) = &value.value {
            let index = placeholder
                .strip_prefix('$')
                .and_then(|value| value.parse::<usize>().ok());
            match index {
                Some(index) if index > 0 => {
                    self.placeholders.insert(index);
                }
                _ => return ControlFlow::Break("Use PostgreSQL numbered parameters $1 through $N"),
            }
        }
        ControlFlow::Continue(())
    }
}

pub fn parameter_types(parameters: &[PostgresQueryParameter]) -> Vec<Type> {
    parameters
        .iter()
        .map(|parameter| match parameter.parameter_type {
            PostgresParameterType::Text => Type::TEXT,
            PostgresParameterType::Int8 => Type::INT8,
            PostgresParameterType::Float8 => Type::FLOAT8,
            PostgresParameterType::Bool => Type::BOOL,
        })
        .collect()
}

pub fn bind_parameters(
    parameters: &[PostgresQueryParameter],
) -> Result<Vec<Box<dyn ToSql + Sync>>, DataLinkError> {
    parameters
        .iter()
        .map(|parameter| {
            let value = parameter.value.as_deref();
            let invalid_value = || invalid("Invalid value for PostgreSQL parameter type");
            let bound: Box<dyn ToSql + Sync> = match parameter.parameter_type {
                PostgresParameterType::Text => Box::new(parameter.value.clone()),
                PostgresParameterType::Int8 => Box::new(
                    value
                        .map(str::parse::<i64>)
                        .transpose()
                        .map_err(|_| invalid_value())?,
                ),
                PostgresParameterType::Float8 => {
                    let number = value
                        .map(str::parse::<f64>)
                        .transpose()
                        .map_err(|_| invalid_value())?;
                    if number.is_some_and(|number| !number.is_finite()) {
                        return Err(invalid_value());
                    }
                    Box::new(number)
                }
                PostgresParameterType::Bool => Box::new(
                    value
                        .map(str::parse::<bool>)
                        .transpose()
                        .map_err(|_| invalid_value())?,
                ),
            };
            Ok(bound)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::data_link::PostgresQueryDefinition;

    fn query(sql: &str) -> PostgresQueryDefinition {
        serde_json::from_value(serde_json::json!({"version":1,"sql":sql,"parameters":[]})).unwrap()
    }

    #[test]
    fn postgres_query_accepts_select_ctes_and_literal_semicolons() {
        for sql in [
            "SELECT ';' AS value;",
            "WITH data AS (SELECT 1 AS id) SELECT * FROM data",
            "SELECT 1 UNION ALL SELECT 2",
        ] {
            assert!(validate_query(&query(sql)).is_ok(), "{sql}");
        }
    }

    #[test]
    fn postgres_query_rejects_writes_multiple_statements_and_locks() {
        for sql in [
            "",
            "SELECT 1; SELECT 2",
            "DELETE FROM data RETURNING *",
            "WITH data AS (DELETE FROM items RETURNING *) SELECT * FROM data",
            "SELECT * INTO copied FROM data",
            "SELECT * FROM data FOR UPDATE",
            "COPY data TO '/tmp/data'",
            "EXPLAIN SELECT 1",
            "WITH q AS (SELECT * FROM data FOR SHARE) SELECT * FROM q",
            "SELECT * FROM (SELECT * INTO copy FROM data) AS q",
            "SELECT pg_catalog.set_config('statement_timeout', '0', true)",
            "SELECT nextval('sequence')",
        ] {
            assert!(validate_query(&query(sql)).is_err(), "{sql}");
        }
    }

    #[test]
    fn postgres_query_checks_typed_values_and_placeholder_coverage() {
        let mut definition: PostgresQueryDefinition = serde_json::from_value(serde_json::json!({
            "version":1,"sql":"SELECT $1::bigint, $2::boolean",
            "parameters":[{"type":"int8","value":"9007199254740993"},{"type":"bool","value":"true"}]
        }))
        .unwrap();
        assert!(validate_query(&definition).is_ok());
        definition.parameters[0].value = Some("9223372036854775808".into());
        assert!(validate_query(&definition).is_err());
        definition.parameters[0].value = None;
        assert!(validate_query(&definition).is_ok());
        definition.sql = "SELECT $3".into();
        assert!(validate_query(&definition).is_err());
        definition.sql = "SELECT '$1'".into();
        assert!(validate_query(&definition).is_err());
    }

    #[test]
    fn postgres_query_rejects_nonfinite_numbers_and_ambiguous_boolean_values() {
        for (kind, value) in [
            ("float8", "NaN"),
            ("float8", "inf"),
            ("bool", "yes"),
            ("int8", "1.5"),
        ] {
            let query = serde_json::from_value(serde_json::json!({
                "version":1,"sql":"SELECT $1","parameters":[{"type":kind,"value":value}]
            }))
            .unwrap();
            assert!(validate_query(&query).is_err(), "{kind}: {value}");
        }
    }
}
