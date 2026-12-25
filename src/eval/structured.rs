use super::{EvalError, Evaluator};
use crate::ast::{Expr, Value};
use indexmap::IndexMap;
use std::path::{Path, PathBuf};

/// A table row as a record, keyed by column name
fn row_record(columns: &[String], row: &[Value]) -> Value {
    Value::Map(columns.iter().cloned().zip(row.iter().cloned()).collect())
}

impl Evaluator {
    pub(crate) fn builtin_typeof(&mut self) -> Result<(), EvalError> {
        let val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("typeof requires a value".into()))?;

        let type_name = match &val {
            // typeof treats numeric-looking strings as numbers (shell compat);
            // everything else defers to Value::type_name()
            Value::Literal(s) | Value::Output(s) => {
                // Shell compat: numeric-looking strings report their numeric type
                let t = s.trim();
                if t.parse::<i64>().is_ok() {
                    "int"
                } else if t.parse::<f64>().is_ok() {
                    "float"
                } else {
                    "string"
                }
            }
            other => other.type_name(),
        };

        self.stack.push(Value::Literal(type_name.to_string()));
        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_record(&mut self) -> Result<(), EvalError> {
        let mut pairs: Vec<(String, Value)> = Vec::new();

        while self.stack.len() >= 2 {
            if matches!(self.stack.last(), Some(Value::Marker)) {
                self.stack.pop();
                break;
            }

            let potential_key = self.stack.get(self.stack.len() - 2);
            match potential_key {
                Some(Value::Literal(_)) | Some(Value::Output(_)) => {}
                _ => {
                    break;
                }
            }

            let value = self.stack.pop().unwrap();
            let key_val = self.stack.pop().unwrap();
            let key = key_val.as_arg().unwrap();
            pairs.push((key, value));
        }

        if matches!(self.stack.last(), Some(Value::Marker)) {
            self.stack.pop();
        }

        pairs.reverse();
        let map: IndexMap<String, Value> = pairs.into_iter().collect();
        self.stack.push(Value::Map(map));
        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_get(&mut self) -> Result<(), EvalError> {
        let key_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("get requires key".into()))?;
        let key = key_val.as_arg().ok_or_else(|| EvalError::TypeError {
            expected: "String".into(),
            got: key_val.type_name().to_string(),
        })?;

        let target = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("get requires record/table".into()))?;

        if key.contains('.') {
            let result = self.deep_get(&target, &key);
            self.stack.push(result);
            self.last_exit_code = 0;
            return Ok(());
        }

        match target {
            Value::Map(map) => match map.get(&key) {
                Some(v) => self.stack.push(v.clone()),
                None => self.stack.push(Value::Nil),
            },
            Value::List(items) => {
                if let Ok(idx) = key.parse::<usize>() {
                    self.stack
                        .push(items.get(idx).cloned().unwrap_or(Value::Nil));
                } else {
                    self.stack.push(Value::Nil);
                }
            }
            Value::Table { columns, rows } => {
                if let Some(col_idx) = columns.iter().position(|c| c == &key) {
                    let values: Vec<Value> = rows
                        .iter()
                        .map(|row| row.get(col_idx).cloned().unwrap_or(Value::Nil))
                        .collect();
                    self.stack.push(Value::List(values));
                } else {
                    self.stack.push(Value::Nil);
                }
            }
            Value::Error {
                kind,
                message,
                code,
                source,
                command,
            } => {
                let field = match key.as_str() {
                    "kind" => Some(Value::Literal(kind)),
                    "message" => Some(Value::Literal(message)),
                    "code" => code.map(|c| Value::Int(c as i64)),
                    "source" => source.map(Value::Literal),
                    "command" => command.map(Value::Literal),
                    _ => None,
                };
                self.stack.push(field.unwrap_or(Value::Nil));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Record, Table, List, or Error".into(),
                    got: target.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_set(&mut self) -> Result<(), EvalError> {
        let value = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("set requires value".into()))?;
        let key_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("set requires key".into()))?;
        let key = key_val.as_arg().ok_or_else(|| EvalError::TypeError {
            expected: "String".into(),
            got: key_val.type_name().to_string(),
        })?;
        let target = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("set requires record".into()))?;

        if key.contains('.') {
            let result = self.deep_set(target, &key, value)?;
            self.stack.push(result);
            self.last_exit_code = 0;
            return Ok(());
        }

        match target {
            Value::Map(mut map) => {
                map.insert(key, value);
                self.stack.push(Value::Map(map));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Record".into(),
                    got: target.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_del(&mut self) -> Result<(), EvalError> {
        let key_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("del requires key".into()))?;
        let key = key_val.as_arg().ok_or_else(|| EvalError::TypeError {
            expected: "String".into(),
            got: key_val.type_name().to_string(),
        })?;
        let target = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("del requires record".into()))?;

        match target {
            Value::Map(mut map) => {
                map.shift_remove(&key);
                self.stack.push(Value::Map(map));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Record".into(),
                    got: target.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_has(&mut self) -> Result<(), EvalError> {
        let key_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("has? requires key".into()))?;
        let key = key_val.as_arg().ok_or_else(|| EvalError::TypeError {
            expected: "String".into(),
            got: key_val.type_name().to_string(),
        })?;
        let target = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("has? requires record".into()))?;

        let has_key = match target {
            Value::Map(map) => map.contains_key(&key),
            Value::Table { columns, .. } => columns.contains(&key),
            _ => false,
        };

        self.stack.push(Value::Bool(has_key));
        self.last_exit_code = if has_key { 0 } else { 1 };
        Ok(())
    }

    pub(crate) fn builtin_keys(&mut self) -> Result<(), EvalError> {
        let target = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("keys requires record".into()))?;

        match target {
            Value::Map(map) => {
                let keys: Vec<Value> = map.keys().map(|k| Value::Literal(k.clone())).collect();
                self.stack.push(Value::List(keys));
            }
            Value::Table { columns, .. } => {
                let keys: Vec<Value> = columns.iter().map(|k| Value::Literal(k.clone())).collect();
                self.stack.push(Value::List(keys));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Record or Table".into(),
                    got: target.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_values(&mut self) -> Result<(), EvalError> {
        let target = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("values requires record".into()))?;

        match target {
            Value::Map(map) => {
                let values: Vec<Value> = map.values().cloned().collect();
                self.stack.push(Value::List(values));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Record".into(),
                    got: target.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_merge(&mut self) -> Result<(), EvalError> {
        let right = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("merge requires two records".into()))?;
        let left = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("merge requires two records".into()))?;

        match (left, right) {
            (Value::Map(mut left_map), Value::Map(right_map)) => {
                left_map.extend(right_map);
                self.stack.push(Value::Map(left_map));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "two Records".into(),
                    got: "non-record values".into(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_table(&mut self) -> Result<(), EvalError> {
        let mut records: Vec<IndexMap<String, Value>> = Vec::new();

        while let Some(val) = self.stack.pop() {
            match val {
                Value::Marker => break,
                Value::Map(map) => records.push(map),
                _ => {
                    return Err(EvalError::TypeError {
                        expected: "Record".into(),
                        got: val.type_name().to_string(),
                    })
                }
            }
        }

        records.reverse();

        if records.is_empty() {
            self.stack.push(Value::Table {
                columns: vec![],
                rows: vec![],
            });
            self.last_exit_code = 0;
            return Ok(());
        }

        let columns: Vec<String> = records[0].keys().cloned().collect();

        let rows: Vec<Vec<Value>> = records
            .iter()
            .map(|rec| {
                columns
                    .iter()
                    .map(|col| rec.get(col).cloned().unwrap_or(Value::Nil))
                    .collect()
            })
            .collect();

        self.stack.push(Value::Table { columns, rows });
        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_where(&mut self) -> Result<(), EvalError> {
        let predicate = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("where requires predicate block".into()))?;
        let pred_block = match predicate {
            Value::Block(exprs) => exprs,
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Block".into(),
                    got: predicate.type_name().to_string(),
                })
            }
        };

        let table = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("where requires table".into()))?;

        match table {
            Value::Table { columns, rows } => {
                self.filter_rows(columns, rows, pred_block, true)?;
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Table".into(),
                    got: table.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    /// Run `block` on a stack of its own that starts with `seed`, and return
    /// that stack. The evaluator's stack is put back whether or not the block
    /// fails.
    pub(crate) fn eval_isolated(
        &mut self,
        block: &[Expr],
        seed: Vec<Value>,
    ) -> Result<Vec<Value>, EvalError> {
        let saved_stack = std::mem::replace(&mut self.stack, seed);
        let result = block.iter().try_for_each(|expr| self.eval_expr(expr));
        let block_stack = std::mem::replace(&mut self.stack, saved_stack);
        result.map(|()| block_stack)
    }

    /// Push the table with only the rows for which `block` succeeds
    /// (`keep_matches`) or fails (`!keep_matches`). If the block errors, the
    /// table and block go back on the stack.
    pub(crate) fn filter_rows(
        &mut self,
        columns: Vec<String>,
        mut rows: Vec<Vec<Value>>,
        block: Vec<Expr>,
        keep_matches: bool,
    ) -> Result<(), EvalError> {
        let keep: Result<Vec<bool>, EvalError> = rows
            .iter()
            .map(|row| {
                self.eval_isolated(&block, vec![row_record(&columns, row)])?;
                Ok((self.last_exit_code == 0) == keep_matches)
            })
            .collect();

        match keep {
            Ok(keep) => {
                let mut keep = keep.into_iter();
                rows.retain(|_| keep.next().unwrap_or(false));
                self.stack.push(Value::Table { columns, rows });
                Ok(())
            }
            Err(e) => {
                self.stack.push(Value::Table { columns, rows });
                self.stack.push(Value::Block(block));
                Err(e)
            }
        }
    }

    pub(crate) fn builtin_sort_by(&mut self) -> Result<(), EvalError> {
        let key_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("sort-by requires key/column".into()))?;

        let data = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("sort-by requires table or list".into()))?;

        match data {
            Value::Table { columns, mut rows } => {
                let col = key_val.as_arg().ok_or_else(|| EvalError::TypeError {
                    expected: "String".into(),
                    got: key_val.type_name().to_string(),
                })?;

                if let Some(col_idx) = columns.iter().position(|c| c == &col) {
                    rows.sort_by(|a, b| {
                        let av = a.get(col_idx).and_then(|v| v.as_arg()).unwrap_or_default();
                        let bv = b.get(col_idx).and_then(|v| v.as_arg()).unwrap_or_default();
                        Self::compare_strings(&av, &bv)
                    });
                }
                self.stack.push(Value::Table { columns, rows });
            }
            Value::List(mut items) => {
                let key_name = key_val.as_arg().unwrap_or_default();

                items.sort_by(|a, b| {
                    let av = Self::extract_sort_key(a, &key_name);
                    let bv = Self::extract_sort_key(b, &key_name);
                    Self::compare_strings(&av, &bv)
                });

                self.stack.push(Value::List(items));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Table or List".into(),
                    got: data.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn extract_sort_key(val: &Value, key: &str) -> String {
        match val {
            Value::Map(m) => m.get(key).and_then(|v| v.as_arg()).unwrap_or_default(),
            _ => val.as_arg().unwrap_or_default(),
        }
    }

    pub(crate) fn compare_strings(a: &str, b: &str) -> std::cmp::Ordering {
        match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(an), Ok(bn)) => an.partial_cmp(&bn).unwrap_or(std::cmp::Ordering::Equal),
            _ => a.cmp(b),
        }
    }

    /// sort-by-desc: Table "col" sort-by-desc -> Table (descending)
    /// Also works on List<Record> like sort-by (issue #26).
    pub(crate) fn builtin_sort_by_desc(&mut self) -> Result<(), EvalError> {
        let key_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("sort-by-desc requires key/column".into()))?;

        let data = self.stack.pop().ok_or_else(|| {
            EvalError::StackUnderflow("sort-by-desc requires table or list".into())
        })?;

        match data {
            Value::Table { columns, mut rows } => {
                let col = key_val.as_arg().ok_or_else(|| EvalError::TypeError {
                    expected: "String".into(),
                    got: key_val.type_name().to_string(),
                })?;

                if let Some(col_idx) = columns.iter().position(|c| c == &col) {
                    rows.sort_by(|a, b| {
                        let av = a.get(col_idx).and_then(|v| v.as_arg()).unwrap_or_default();
                        let bv = b.get(col_idx).and_then(|v| v.as_arg()).unwrap_or_default();
                        Self::compare_strings(&bv, &av)
                    });
                }
                self.stack.push(Value::Table { columns, rows });
            }
            Value::List(mut items) => {
                let key_name = key_val.as_arg().unwrap_or_default();

                items.sort_by(|a, b| {
                    let av = Self::extract_sort_key(a, &key_name);
                    let bv = Self::extract_sort_key(b, &key_name);
                    Self::compare_strings(&bv, &av)
                });

                self.stack.push(Value::List(items));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Table or List".into(),
                    got: data.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    /// Pop a Table from the stack (helper for table ops, issue #26)
    fn pop_table(&mut self, op: &str) -> Result<(Vec<String>, Vec<Vec<Value>>), EvalError> {
        let val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow(format!("{} requires a table", op)))?;
        match val {
            Value::Table { columns, rows } => Ok((columns, rows)),
            other => {
                let err = EvalError::TypeError {
                    expected: "Table".into(),
                    got: other.type_name().to_string(),
                };
                self.stack.push(other);
                Err(err)
            }
        }
    }

    /// join-on: LeftTable RightTable "leftKey" "rightKey" join-on -> Table
    ///
    /// Inner join: rows are combined where left[leftKey] == right[rightKey]
    /// (string comparison via as_arg). The right table's key column is
    /// dropped; any other right column whose name collides with a left
    /// column is suffixed with "_right".
    pub(crate) fn builtin_join_on(&mut self) -> Result<(), EvalError> {
        let right_key = self.pop_string()?;
        let left_key = self.pop_string()?;
        let (right_cols, right_rows) = self.pop_table("join-on")?;
        let (left_cols, left_rows) = self.pop_table("join-on")?;

        let left_idx = left_cols
            .iter()
            .position(|c| c == &left_key)
            .ok_or_else(|| {
                EvalError::ExecError(format!(
                    "join-on: column '{}' not found in left table",
                    left_key
                ))
            })?;
        let right_idx = right_cols
            .iter()
            .position(|c| c == &right_key)
            .ok_or_else(|| {
                EvalError::ExecError(format!(
                    "join-on: column '{}' not found in right table",
                    right_key
                ))
            })?;

        // Output columns: left columns, then right columns minus the join key
        // (collisions suffixed with "_right")
        let mut columns = left_cols.clone();
        let mut right_out_indices: Vec<usize> = Vec::new();
        for (i, rc) in right_cols.iter().enumerate() {
            if i == right_idx {
                continue;
            }
            right_out_indices.push(i);
            if left_cols.contains(rc) {
                columns.push(format!("{}_right", rc));
            } else {
                columns.push(rc.clone());
            }
        }

        let mut rows: Vec<Vec<Value>> = Vec::new();
        for lrow in &left_rows {
            let lkey = lrow.get(left_idx).and_then(|v| v.as_arg());
            for rrow in &right_rows {
                let rkey = rrow.get(right_idx).and_then(|v| v.as_arg());
                if lkey.is_some() && lkey == rkey {
                    let mut row = lrow.clone();
                    for &i in &right_out_indices {
                        row.push(rrow.get(i).cloned().unwrap_or(Value::Nil));
                    }
                    rows.push(row);
                }
            }
        }

        self.stack.push(Value::Table { columns, rows });
        self.last_exit_code = 0;
        Ok(())
    }

    /// add-column: Table Block "name" add-column -> Table
    ///
    /// Adds a new column computed by running Block once per row with the
    /// row pushed as a Record; the block's result (top of stack) becomes
    /// the cell value.
    pub(crate) fn builtin_add_column(&mut self) -> Result<(), EvalError> {
        let name_value = self.stack.last().cloned();
        let name = self.pop_string()?;
        let block = self.pop_block()?;
        let (mut columns, mut rows) = self.pop_table("add-column")?;

        let cells: Result<Vec<Value>, EvalError> = rows
            .iter()
            .map(|row| {
                let mut stack = self.eval_isolated(&block, vec![row_record(&columns, row)])?;
                Ok(stack.pop().unwrap_or(Value::Nil))
            })
            .collect();
        let cells = match cells {
            Ok(cells) => cells,
            Err(e) => {
                self.stack.push(Value::Table { columns, rows });
                self.stack.push(Value::Block(block));
                self.stack.extend(name_value);
                return Err(e);
            }
        };

        for (row, cell) in rows.iter_mut().zip(cells) {
            row.push(cell);
        }
        columns.push(name);
        self.stack.push(Value::Table { columns, rows });
        self.last_exit_code = 0;
        Ok(())
    }

    /// map-column: Table "col" Block map-column -> Table
    ///
    /// Transforms column `col` in place by running Block once per row with
    /// the current cell value pushed; the block's result replaces the cell.
    pub(crate) fn builtin_map_column(&mut self) -> Result<(), EvalError> {
        let block = self.pop_block()?;
        let col_value = self.stack.last().cloned();
        let col = self.pop_string()?;
        let (columns, mut rows) = self.pop_table("map-column")?;

        let col_idx = columns.iter().position(|c| c == &col).ok_or_else(|| {
            EvalError::ExecError(format!("map-column: column '{}' not found", col))
        })?;

        let cells: Result<Vec<Value>, EvalError> = rows
            .iter()
            .map(|row| {
                let cell = row.get(col_idx).cloned().unwrap_or(Value::Nil);
                let mut stack = self.eval_isolated(&block, vec![cell])?;
                Ok(stack.pop().unwrap_or(Value::Nil))
            })
            .collect();
        let cells = match cells {
            Ok(cells) => cells,
            Err(e) => {
                self.stack.push(Value::Table { columns, rows });
                self.stack.extend(col_value);
                self.stack.push(Value::Block(block));
                return Err(e);
            }
        };

        for (row, new_cell) in rows.iter_mut().zip(cells) {
            if let Some(cell) = row.get_mut(col_idx) {
                *cell = new_cell;
            }
        }
        self.stack.push(Value::Table { columns, rows });
        self.last_exit_code = 0;
        Ok(())
    }

    /// rename-column: Table "old" "new" rename-column -> Table
    pub(crate) fn builtin_rename_column(&mut self) -> Result<(), EvalError> {
        let new_name = self.pop_string()?;
        let old_name = self.pop_string()?;
        let (mut columns, rows) = self.pop_table("rename-column")?;

        let idx = columns.iter().position(|c| c == &old_name).ok_or_else(|| {
            EvalError::ExecError(format!("rename-column: column '{}' not found", old_name))
        })?;
        columns[idx] = new_name;

        self.stack.push(Value::Table { columns, rows });
        self.last_exit_code = 0;
        Ok(())
    }

    /// transpose: Table transpose -> Table (columns and rows swapped)
    ///
    /// The result has a "column" column holding the original column names,
    /// plus one column per original row (named "0", "1", ...). Column order
    /// is deterministic (insertion order).
    pub(crate) fn builtin_transpose(&mut self) -> Result<(), EvalError> {
        let (columns, rows) = self.pop_table("transpose")?;

        let mut new_columns: Vec<String> = Vec::with_capacity(rows.len() + 1);
        new_columns.push("column".to_string());
        for i in 0..rows.len() {
            new_columns.push(i.to_string());
        }

        let new_rows: Vec<Vec<Value>> = columns
            .iter()
            .enumerate()
            .map(|(col_idx, col_name)| {
                let mut row: Vec<Value> = Vec::with_capacity(rows.len() + 1);
                row.push(Value::Literal(col_name.clone()));
                for r in &rows {
                    row.push(r.get(col_idx).cloned().unwrap_or(Value::Nil));
                }
                row
            })
            .collect();

        self.stack.push(Value::Table {
            columns: new_columns,
            rows: new_rows,
        });
        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_select(&mut self) -> Result<(), EvalError> {
        let cols_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("select requires column list".into()))?;

        let cols: Vec<String> = match cols_val {
            Value::List(items) => items.iter().filter_map(|v| v.as_arg()).collect(),
            Value::Block(exprs) => exprs
                .iter()
                .filter_map(|e| match e {
                    Expr::Literal(s) => Some(s.clone()),
                    Expr::Quoted { content, .. } => Some(content.clone()),
                    _ => None,
                })
                .collect(),
            _ => {
                return Err(EvalError::TypeError {
                    expected: "List or Block".into(),
                    got: cols_val.type_name().to_string(),
                })
            }
        };

        let table = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("select requires table".into()))?;

        match table {
            Value::Table { columns, rows } => {
                let indices: Vec<usize> = cols
                    .iter()
                    .filter_map(|c| columns.iter().position(|col| col == c))
                    .collect();

                let new_rows: Vec<Vec<Value>> = rows
                    .iter()
                    .map(|row| {
                        indices
                            .iter()
                            .map(|&i| row.get(i).cloned().unwrap_or(Value::Nil))
                            .collect()
                    })
                    .collect();

                self.stack.push(Value::Table {
                    columns: cols,
                    rows: new_rows,
                });
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Table".into(),
                    got: table.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_first(&mut self) -> Result<(), EvalError> {
        let n_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("first requires count".into()))?;
        let n: usize = n_val.as_arg().and_then(|s| s.parse().ok()).unwrap_or(1);

        let table = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("first requires table".into()))?;

        match table {
            Value::Table { columns, rows } => {
                let new_rows: Vec<Vec<Value>> = rows.into_iter().take(n).collect();
                self.stack.push(Value::Table {
                    columns,
                    rows: new_rows,
                });
            }
            Value::List(items) => {
                let new_items: Vec<Value> = items.into_iter().take(n).collect();
                self.stack.push(Value::List(new_items));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Table or List".into(),
                    got: table.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_last(&mut self) -> Result<(), EvalError> {
        let n_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("last requires count".into()))?;
        let n: usize = n_val.as_arg().and_then(|s| s.parse().ok()).unwrap_or(1);

        let table = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("last requires table".into()))?;

        match table {
            Value::Table { columns, rows } => {
                let len = rows.len();
                let skip = len.saturating_sub(n);
                let new_rows: Vec<Vec<Value>> = rows.into_iter().skip(skip).collect();
                self.stack.push(Value::Table {
                    columns,
                    rows: new_rows,
                });
            }
            Value::List(items) => {
                let len = items.len();
                let skip = len.saturating_sub(n);
                let new_items: Vec<Value> = items.into_iter().skip(skip).collect();
                self.stack.push(Value::List(new_items));
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Table or List".into(),
                    got: table.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_nth(&mut self) -> Result<(), EvalError> {
        let n_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("nth requires index".into()))?;
        let n: usize = n_val.as_arg().and_then(|s| s.parse().ok()).unwrap_or(0);

        let table = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("nth requires table".into()))?;

        match table {
            Value::Table { columns, rows } => {
                if n < rows.len() {
                    let row = &rows[n];
                    let record: IndexMap<String, Value> = columns
                        .iter()
                        .zip(row.iter())
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                    self.stack.push(Value::Map(record));
                } else {
                    self.stack.push(Value::Nil);
                }
            }
            Value::List(items) => {
                if n < items.len() {
                    self.stack.push(items[n].clone());
                } else {
                    self.stack.push(Value::Nil);
                }
            }
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Table or List".into(),
                    got: table.type_name().to_string(),
                })
            }
        }

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_try(&mut self) -> Result<(), EvalError> {
        let block = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("try requires block".into()))?;

        let exprs = match block {
            Value::Block(exprs) => exprs,
            _ => {
                return Err(EvalError::TypeError {
                    expected: "Block".into(),
                    got: block.type_name().to_string(),
                })
            }
        };

        let saved_stack = self.stack.clone();

        let result = (|| -> Result<(), EvalError> {
            for expr in &exprs {
                self.eval_expr(expr)?;
            }
            Ok(())
        })();

        match result {
            Ok(()) => {
                self.last_exit_code = 0;
            }
            Err(e) => {
                self.stack = saved_stack;
                self.stack.push(Value::Error {
                    kind: "eval_error".to_string(),
                    message: e.to_string(),
                    code: Some(self.last_exit_code),
                    source: None,
                    command: None,
                });
                self.last_exit_code = 1;
            }
        }

        Ok(())
    }

    pub(crate) fn builtin_error_predicate(&mut self) -> Result<(), EvalError> {
        let val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("error? requires value".into()))?;

        let is_error = matches!(val, Value::Error { .. });
        self.stack.push(val);
        self.stack.push(Value::Bool(is_error));

        self.last_exit_code = if is_error { 0 } else { 1 };
        Ok(())
    }

    /// Check if value is nil (non-destructive)
    /// Usage: value nil?
    pub(crate) fn builtin_nil_predicate(&mut self) -> Result<(), EvalError> {
        let val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("nil? requires value".into()))?;

        let is_nil = matches!(val, Value::Nil);
        self.stack.push(val);
        self.stack.push(Value::Bool(is_nil));

        self.last_exit_code = if is_nil { 0 } else { 1 };
        Ok(())
    }

    /// Check if value is a number (non-destructive)
    /// Includes Value::Number and string literals that parse as f64
    /// Usage: value number?
    pub(crate) fn builtin_number_predicate(&mut self) -> Result<(), EvalError> {
        let val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("number? requires value".into()))?;

        let is_number = match &val {
            Value::Number(_) | Value::Int(_) => true,
            Value::Literal(s) | Value::Output(s) => s.trim().parse::<f64>().is_ok(),
            _ => false,
        };
        self.stack.push(val);

        self.last_exit_code = if is_number { 0 } else { 1 };
        Ok(())
    }

    /// Check if value is a string (non-destructive)
    /// Usage: value string?
    pub(crate) fn builtin_string_predicate(&mut self) -> Result<(), EvalError> {
        let val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("string? requires value".into()))?;

        let is_string = matches!(val, Value::Literal(_) | Value::Output(_));
        self.stack.push(val);

        self.last_exit_code = if is_string { 0 } else { 1 };
        Ok(())
    }

    /// Check if value is a list/array (non-destructive)
    /// Usage: value array?
    pub(crate) fn builtin_array_predicate(&mut self) -> Result<(), EvalError> {
        let val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("array? requires value".into()))?;

        let is_array = matches!(val, Value::List(_));
        self.stack.push(val);

        self.last_exit_code = if is_array { 0 } else { 1 };
        Ok(())
    }

    /// Check if value is a block/function (non-destructive)
    /// Usage: value function?
    pub(crate) fn builtin_function_predicate(&mut self) -> Result<(), EvalError> {
        let val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("function? requires value".into()))?;

        let is_function = matches!(val, Value::Block(_));
        self.stack.push(val);

        self.last_exit_code = if is_function { 0 } else { 1 };
        Ok(())
    }

    /// Logical NOT: invert last exit code
    /// Usage: <expr> not
    pub(crate) fn builtin_not(&mut self) -> Result<(), EvalError> {
        self.last_exit_code = if self.last_exit_code == 0 { 1 } else { 0 };
        Ok(())
    }

    /// Logical XOR: true if exactly one of two values is truthy (exit code 0)
    /// Usage: <expr1> <expr2> xor
    /// Pops two booleans/values, checks their truthiness, XORs them
    pub(crate) fn builtin_xor(&mut self) -> Result<(), EvalError> {
        let b = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("xor requires two values".into()))?;
        let a = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("xor requires two values".into()))?;

        let a_truthy = Self::value_is_truthy(&a);
        let b_truthy = Self::value_is_truthy(&b);

        self.last_exit_code = if a_truthy ^ b_truthy { 0 } else { 1 };
        Ok(())
    }

    /// Logical NAND: true unless both values are truthy
    /// Usage: <expr1> <expr2> nand
    pub(crate) fn builtin_nand(&mut self) -> Result<(), EvalError> {
        let b = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("nand requires two values".into()))?;
        let a = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("nand requires two values".into()))?;

        let a_truthy = Self::value_is_truthy(&a);
        let b_truthy = Self::value_is_truthy(&b);

        self.last_exit_code = if a_truthy && b_truthy { 1 } else { 0 };
        Ok(())
    }

    /// Logical NOR: true only if both values are falsy
    /// Usage: <expr1> <expr2> nor
    pub(crate) fn builtin_nor(&mut self) -> Result<(), EvalError> {
        let b = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("nor requires two values".into()))?;
        let a = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("nor requires two values".into()))?;

        let a_truthy = Self::value_is_truthy(&a);
        let b_truthy = Self::value_is_truthy(&b);

        self.last_exit_code = if !a_truthy && !b_truthy { 0 } else { 1 };
        Ok(())
    }

    /// Determine if a value is truthy
    /// Truthy: true, non-zero numbers, non-empty strings/lists/maps
    /// Falsy: false, 0, nil, empty strings/lists/maps, errors
    fn value_is_truthy(val: &Value) -> bool {
        match val {
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0,
            Value::Int(i) => *i != 0,
            Value::Nil => false,
            Value::Literal(s) | Value::Output(s) => !s.is_empty(),
            Value::List(items) => !items.is_empty(),
            Value::Map(map) => !map.is_empty(),
            Value::Error { .. } => false,
            Value::Block(_) => true,
            Value::Table { rows, .. } => !rows.is_empty(),
            Value::Marker => false,
            Value::Media { .. } => true,
            Value::Link { .. } => true,
            Value::Bytes(data) => !data.is_empty(),
            Value::BigInt(n) => !n.to_bytes_be().is_empty(),
            Value::Future { .. } => true,
        }
    }

    pub(crate) fn builtin_throw(&mut self) -> Result<(), EvalError> {
        let msg_val = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("throw requires message".into()))?;
        let message = msg_val
            .as_arg()
            .unwrap_or_else(|| "unknown error".to_string());

        self.stack.push(Value::Error {
            kind: "thrown".to_string(),
            message,
            code: None,
            source: None,
            command: None,
        });

        self.last_exit_code = 1;
        Ok(())
    }

    pub(crate) fn builtin_tap(&mut self) -> Result<(), EvalError> {
        let block = match self.stack.pop() {
            Some(Value::Block(b)) => b,
            Some(other) => {
                return Err(EvalError::TypeError {
                    expected: "Block".into(),
                    got: other.type_name().to_string(),
                })
            }
            None => return Err(EvalError::StackUnderflow("tap requires block".into())),
        };

        let original =
            self.stack.last().cloned().ok_or_else(|| {
                EvalError::StackUnderflow("tap requires a value under block".into())
            })?;

        let depth_before_original = self.stack.len() - 1;

        for expr in &block {
            self.eval_expr(expr)?;
        }

        self.stack.truncate(depth_before_original);
        self.stack.push(original);

        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_dip(&mut self) -> Result<(), EvalError> {
        let block = match self.stack.pop() {
            Some(Value::Block(b)) => b,
            Some(other) => {
                return Err(EvalError::TypeError {
                    expected: "Block".into(),
                    got: other.type_name().to_string(),
                })
            }
            None => return Err(EvalError::StackUnderflow("dip requires block".into())),
        };

        let saved = self
            .stack
            .pop()
            .ok_or_else(|| EvalError::StackUnderflow("dip requires a value under block".into()))?;

        for expr in &block {
            self.eval_expr(expr)?;
        }

        self.stack.push(saved);
        self.last_exit_code = 0;
        Ok(())
    }

    pub(crate) fn builtin_ls_table(&mut self) -> Result<(), EvalError> {
        use super::shell_native::modified_timestamp;
        use std::fs;

        let dir_path = if let Some(val) = self.stack.last() {
            if let Some(s) = val.as_arg() {
                if !s.starts_with('-') && (Path::new(&s).exists() || s.contains('/')) {
                    self.stack.pop();
                    PathBuf::from(self.expand_tilde(&s))
                } else {
                    self.cwd.clone()
                }
            } else {
                self.cwd.clone()
            }
        } else {
            self.cwd.clone()
        };

        let entries = fs::read_dir(&dir_path).map_err(|e| {
            EvalError::IoError(std::io::Error::new(
                e.kind(),
                format!("{}: {}", dir_path.display(), e),
            ))
        })?;

        let columns = vec![
            "name".to_string(),
            "type".to_string(),
            "size".to_string(),
            "modified".to_string(),
        ];

        let mut rows: Vec<Vec<Value>> = Vec::new();

        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let metadata = entry.metadata();

            let (file_type, size, modified) = if let Ok(meta) = &metadata {
                let ft = if meta.is_dir() {
                    "dir"
                } else if meta.is_file() {
                    "file"
                } else {
                    "other"
                };
                let sz = meta.len();
                let mod_time = modified_timestamp(meta);
                (ft.to_string(), sz, mod_time)
            } else {
                ("unknown".to_string(), 0, 0)
            };

            rows.push(vec![
                Value::Literal(name),
                Value::Literal(file_type),
                Value::Int(size as i64),
                Value::Int(modified),
            ]);
        }

        rows.sort_by(|a, b| {
            let name_a = a.first().and_then(|v| v.as_arg()).unwrap_or_default();
            let name_b = b.first().and_then(|v| v.as_arg()).unwrap_or_default();
            name_a.cmp(&name_b)
        });

        self.stack.push(Value::Table { columns, rows });
        self.last_exit_code = 0;
        Ok(())
    }
}
