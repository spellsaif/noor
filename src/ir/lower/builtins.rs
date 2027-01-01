use super::*;

impl<'a> LowerCtx<'a> {
    pub(super) fn lower_builtin_expr(
        &mut self,
        expr: &TypedExpr,
        consume_value: bool,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
        is_owned_rvalue: &mut bool,
    ) -> Result<IrExprKind, String> {
        match &expr.kind {
            TypedExprKind::BuiltinCall { op, args } => {
                if op.returns_owned() {
                    *is_owned_rvalue = true;
                }
                let mut ir_args = Vec::with_capacity(args.len());
                for a in args {
                    ir_args.push(self.lower_expr(a, false, pre, post_writes, temp_drops)?);
                }
                Ok(IrExprKind::BuiltinCall {
                    op: *op,
                    args: ir_args,
                })
            }
            TypedExprKind::ArenaAlloc { .. }
            | TypedExprKind::ArenaGet { .. }
            | TypedExprKind::ArenaSet { .. }
            | TypedExprKind::ArenaWithMut { .. } => {
                self.lower_arena_expr(expr, pre, post_writes, temp_drops)
            }
            TypedExprKind::MapNew { .. }
            | TypedExprKind::MapLen { .. }
            | TypedExprKind::MapKeys { .. }
            | TypedExprKind::MapContains { .. }
            | TypedExprKind::MapInsert { .. }
            | TypedExprKind::MapRemove { .. }
            | TypedExprKind::MapWith { .. }
            | TypedExprKind::MapWithMut { .. }
            | TypedExprKind::MapUpsert { .. } => {
                self.lower_map_expr(expr, pre, post_writes, temp_drops, is_owned_rvalue)
            }
            TypedExprKind::PoolNew { .. }
            | TypedExprKind::PoolLen { .. }
            | TypedExprKind::PoolInsert { .. }
            | TypedExprKind::PoolContains { .. }
            | TypedExprKind::PoolRemove { .. }
            | TypedExprKind::PoolGet { .. }
            | TypedExprKind::PoolTryGet { .. }
            | TypedExprKind::ListTryGet { .. }
            | TypedExprKind::MapTryGet { .. }
            | TypedExprKind::PoolWith { .. }
            | TypedExprKind::PoolWithMut { .. }
            | TypedExprKind::PoolWithPairMut { .. } => self.lower_pool_and_try_get_expr(
                expr,
                consume_value,
                pre,
                post_writes,
                temp_drops,
                is_owned_rvalue,
            ),
            TypedExprKind::SharedNew { .. }
            | TypedExprKind::SharedWith { .. }
            | TypedExprKind::SharedGet { .. }
            | TypedExprKind::SharedDowngrade { .. }
            | TypedExprKind::SharedStrongCount { .. }
            | TypedExprKind::SharedWeakCount { .. }
            | TypedExprKind::WeakUpgrade { .. }
            | TypedExprKind::WeakStrongCount { .. }
            | TypedExprKind::WeakWeakCount { .. }
            | TypedExprKind::MutexNew { .. }
            | TypedExprKind::MutexLock { .. }
            | TypedExprKind::MutexGet { .. }
            | TypedExprKind::RwLockNew { .. }
            | TypedExprKind::RwLockRead { .. }
            | TypedExprKind::RwLockWrite { .. }
            | TypedExprKind::RwLockGet { .. } => {
                self.lower_sync_expr(expr, pre, post_writes, temp_drops, is_owned_rvalue)
            }
            TypedExprKind::SpawnThread { .. }
            | TypedExprKind::ThreadJoin { .. }
            | TypedExprKind::ChannelNew { .. }
            | TypedExprKind::ChannelBounded { .. }
            | TypedExprKind::ChannelSender { .. }
            | TypedExprKind::ChannelReceiver { .. }
            | TypedExprKind::ChannelSend { .. }
            | TypedExprKind::ChannelRecv { .. }
            | TypedExprKind::ChannelClose { .. }
            | TypedExprKind::SenderSend { .. }
            | TypedExprKind::SenderClose { .. }
            | TypedExprKind::ReceiverRecv { .. } => {
                self.lower_thread_channel_expr(expr, pre, post_writes, temp_drops, is_owned_rvalue)
            }
            TypedExprKind::Print { .. }
            | TypedExprKind::Println { .. }
            | TypedExprKind::Assert { .. }
            | TypedExprKind::StringWithCstr { .. }
            | TypedExprKind::StringWithBytes { .. }
            | TypedExprKind::ExternCall { .. }
            | TypedExprKind::Await { .. }
            | TypedExprKind::BlockOn { .. }
            | TypedExprKind::YieldNow { .. }
            | TypedExprKind::SleepMs { .. }
            | TypedExprKind::JoinFutures { .. }
            | TypedExprKind::SelectFutures { .. }
            | TypedExprKind::SpawnTask { .. } => {
                self.lower_io_and_async_expr(expr, pre, post_writes, temp_drops, is_owned_rvalue)
            }
            TypedExprKind::TryResult { .. } | TypedExprKind::TryOption { .. } => {
                self.lower_try_expr(expr, pre, post_writes, temp_drops, is_owned_rvalue)
            }
            TypedExprKind::DynCoerce { .. }
            | TypedExprKind::BoxDynNew { .. }
            | TypedExprKind::DynMethodCall { .. }
            | TypedExprKind::ClosureNew { .. }
            | TypedExprKind::ClosureCall { .. } => {
                self.lower_dyn_and_closure_expr(expr, pre, post_writes, temp_drops, is_owned_rvalue)
            }
            _ => unreachable!("lower_builtin_expr called on core expr"),
        }
    }

    fn lower_arena_expr(
        &mut self,
        expr: &TypedExpr,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
    ) -> Result<IrExprKind, String> {
        let kind = match &expr.kind {
            TypedExprKind::ArenaAlloc {
                arena,
                elem_ty,
                ref_id,
                val,
            } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_val = self.lower_expr(val, false, pre, post_writes, temp_drops)?;
                IrExprKind::ArenaAlloc {
                    arena: Box::new(ir_arena),
                    elem_ty: *elem_ty,
                    ref_id: *ref_id,
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::ArenaGet { arena, elem_ty, r } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_r = self.lower_expr(r, false, pre, post_writes, temp_drops)?;
                IrExprKind::ArenaGet {
                    arena: Box::new(ir_arena),
                    elem_ty: *elem_ty,
                    r: Box::new(ir_r),
                }
            }

            TypedExprKind::ArenaSet {
                arena,
                elem_ty,
                r,
                val,
            } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_r = self.lower_expr(r, false, pre, post_writes, temp_drops)?;
                let ir_val = self.lower_expr(val, false, pre, post_writes, temp_drops)?;
                IrExprKind::ArenaSet {
                    arena: Box::new(ir_arena),
                    elem_ty: *elem_ty,
                    r: Box::new(ir_r),
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::ArenaWithMut {
                arena,
                elem_ty,
                r,
                callback,
            } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_r = self.lower_expr(r, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::ArenaWithMut {
                    arena: Box::new(ir_arena),
                    elem_ty: *elem_ty,
                    r: Box::new(ir_r),
                    callback: Box::new(ir_cb),
                }
            }

            _ => unreachable!("lower_arena_expr called on unexpected expr"),
        };
        Ok(kind)
    }

    fn lower_map_expr(
        &mut self,
        expr: &TypedExpr,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
        is_owned_rvalue: &mut bool,
    ) -> Result<IrExprKind, String> {
        macro_rules! lb {
            ($e:expr) => {
                Box::new(self.lower_expr($e, false, pre, post_writes, temp_drops)?)
            };
        }
        let kind = match &expr.kind {
            TypedExprKind::MapNew { map_id } => {
                *is_owned_rvalue = true;
                IrExprKind::MapNew { map_id: *map_id }
            }

            TypedExprKind::MapLen { expr: inner } => IrExprKind::MapLen { expr: lb!(inner) },

            TypedExprKind::MapKeys {
                map,
                map_id,
                list_id,
            } => {
                *is_owned_rvalue = true;
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                IrExprKind::MapKeys {
                    map: Box::new(ir_map),
                    map_id: *map_id,
                    list_id: *list_id,
                }
            }

            TypedExprKind::MapContains { map, key } => IrExprKind::MapContains { map: lb!(map), key: lb!(key) },

            TypedExprKind::MapInsert { map, key, val } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key =
                    self.lower_expr(key, !key.ty.is_copy(), pre, post_writes, temp_drops)?;
                let ir_val =
                    self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                IrExprKind::MapInsert {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::MapRemove {
                map,
                key,
                option_enum,
            } => {
                *is_owned_rvalue = true;
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key = self.lower_expr(key, false, pre, post_writes, temp_drops)?;
                IrExprKind::MapRemove {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::MapWith { map, key, callback } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key = self.lower_expr(key, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::MapWith {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::MapWithMut { map, key, callback } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key = self.lower_expr(key, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::MapWithMut {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::MapUpsert {
                map,
                key,
                default_val,
                callback,
            } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key =
                    self.lower_expr(key, !key.ty.is_copy(), pre, post_writes, temp_drops)?;
                let ir_def = self.lower_expr(
                    default_val,
                    !default_val.ty.is_copy(),
                    pre,
                    post_writes,
                    temp_drops,
                )?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::MapUpsert {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    default_val: Box::new(ir_def),
                    callback: Box::new(ir_cb),
                }
            }

            _ => unreachable!("lower_map_expr called on unexpected expr"),
        };
        Ok(kind)
    }

    fn lower_pool_and_try_get_expr(
        &mut self,
        expr: &TypedExpr,
        consume_value: bool,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
        is_owned_rvalue: &mut bool,
    ) -> Result<IrExprKind, String> {
        macro_rules! lb {
            ($e:expr) => {
                Box::new(self.lower_expr($e, false, pre, post_writes, temp_drops)?)
            };
        }
        let ty = expr.ty;
        let kind = match &expr.kind {
            TypedExprKind::PoolNew { pool_id } => {
                *is_owned_rvalue = true;
                IrExprKind::PoolNew { pool_id: *pool_id }
            }

            TypedExprKind::PoolLen { expr: inner } => IrExprKind::PoolLen { expr: lb!(inner) },

            TypedExprKind::PoolInsert {
                pool,
                val,
                handle_id,
            } => {
                if let Some((root, _)) = self.extract_root_for_assign(pool)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.insert()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_val =
                    self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                IrExprKind::PoolInsert {
                    pool: Box::new(ir_pool),
                    val: Box::new(ir_val),
                    handle_id: *handle_id,
                }
            }

            TypedExprKind::PoolContains { pool, handle } => IrExprKind::PoolContains { pool: lb!(pool), handle: lb!(handle) },

            TypedExprKind::PoolRemove {
                pool,
                handle,
                option_enum,
            } => {
                *is_owned_rvalue = true;
                if let Some((root, _)) = self.extract_root_for_assign(pool)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.remove()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                IrExprKind::PoolRemove {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_h),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::PoolGet { pool, handle } => {
                if consume_value && !ty.is_copy() {
                    return Err(format!(
                        "{}: cannot move out of Pool element (use `.remove()`, `.with()`, or `.clone()`)",
                        self.err_prefix()
                    ));
                }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                IrExprKind::PoolGet {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_h),
                }
            }

            TypedExprKind::PoolTryGet {
                pool,
                handle,
                option_enum,
            } => {
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_handle = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                IrExprKind::PoolTryGet {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_handle),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::ListTryGet {
                list,
                index,
                option_enum,
            } => {
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                let ir_index = self.lower_expr(index, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListTryGet {
                    list: Box::new(ir_list),
                    index: Box::new(ir_index),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::MapTryGet {
                map,
                key,
                option_enum,
            } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key = self.lower_expr(key, false, pre, post_writes, temp_drops)?;
                IrExprKind::MapTryGet {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::PoolWith {
                pool,
                handle,
                callback,
            } => {
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::PoolWith {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_h),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::PoolWithMut {
                pool,
                handle,
                callback,
            } => {
                if let Some((root, _)) = self.extract_root_for_assign(pool)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.with_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::PoolWithMut {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_h),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::PoolWithPairMut {
                pool,
                h1,
                h2,
                callback,
            } => {
                if let Some((root, _)) = self.extract_root_for_assign(pool)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.with_pair_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h1 = self.lower_expr(h1, false, pre, post_writes, temp_drops)?;
                let ir_h2 = self.lower_expr(h2, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::PoolWithPairMut {
                    pool: Box::new(ir_pool),
                    h1: Box::new(ir_h1),
                    h2: Box::new(ir_h2),
                    callback: Box::new(ir_cb),
                }
            }

            _ => unreachable!("lower_pool_and_try_get_expr called on unexpected expr"),
        };
        Ok(kind)
    }

    fn lower_sync_expr(
        &mut self,
        expr: &TypedExpr,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
        is_owned_rvalue: &mut bool,
    ) -> Result<IrExprKind, String> {
        macro_rules! lb {
            ($e:expr) => {
                Box::new(self.lower_expr($e, false, pre, post_writes, temp_drops)?)
            };
        }
        let kind = match &expr.kind {
            TypedExprKind::SharedNew { shared_id, val } => {
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::SharedNew {
                    shared_id: *shared_id,
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::SharedWith { shared, callback } => {
                let ir_shared = self.lower_expr(shared, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::SharedWith {
                    shared: Box::new(ir_shared),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::SharedGet { expr } => IrExprKind::SharedGet { expr: lb!(expr) },

            TypedExprKind::SharedDowngrade { expr, weak_id } => {
                let ir_expr = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::SharedDowngrade {
                    expr: Box::new(ir_expr),
                    weak_id: *weak_id,
                }
            }

            TypedExprKind::SharedStrongCount { expr } => IrExprKind::SharedStrongCount { expr: lb!(expr) },

            TypedExprKind::SharedWeakCount { expr } => IrExprKind::SharedWeakCount { expr: lb!(expr) },

            TypedExprKind::WeakUpgrade {
                weak,
                shared_id,
                option_enum,
            } => {
                let ir_weak = self.lower_expr(weak, false, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::WeakUpgrade {
                    weak: Box::new(ir_weak),
                    shared_id: *shared_id,
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::WeakStrongCount { expr } => IrExprKind::WeakStrongCount { expr: lb!(expr) },

            TypedExprKind::WeakWeakCount { expr } => IrExprKind::WeakWeakCount { expr: lb!(expr) },

            TypedExprKind::MutexNew { mutex_id, val } => {
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::MutexNew {
                    mutex_id: *mutex_id,
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::MutexLock { mutex, callback } => {
                let ir_mtx = self.lower_expr(mutex, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::MutexLock {
                    mutex: Box::new(ir_mtx),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::MutexGet { expr } => IrExprKind::MutexGet { expr: lb!(expr) },

            TypedExprKind::RwLockNew { rwlock_id, val } => {
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::RwLockNew {
                    rwlock_id: *rwlock_id,
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::RwLockRead { rwlock, callback } => {
                let ir_rw = self.lower_expr(rwlock, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::RwLockRead {
                    rwlock: Box::new(ir_rw),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::RwLockWrite { rwlock, callback } => {
                let ir_rw = self.lower_expr(rwlock, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::RwLockWrite {
                    rwlock: Box::new(ir_rw),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::RwLockGet { expr } => IrExprKind::RwLockGet { expr: lb!(expr) },

            _ => unreachable!("lower_sync_expr called on unexpected expr"),
        };
        Ok(kind)
    }

    fn lower_thread_channel_expr(
        &mut self,
        expr: &TypedExpr,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
        is_owned_rvalue: &mut bool,
    ) -> Result<IrExprKind, String> {
        macro_rules! lb {
            ($e:expr) => {
                Box::new(self.lower_expr($e, false, pre, post_writes, temp_drops)?)
            };
        }
        let ty = expr.ty;
        let kind = match &expr.kind {
            TypedExprKind::SpawnThread {
                thread_id,
                captures,
                body,
                return_type,
            } => {
                let lifted_id = *self.next_thread_id;
                *self.next_thread_id += 1;

                let mut spawn_args = Vec::with_capacity(captures.len());
                let mut lifted_caps = Vec::with_capacity(captures.len());
                for (cap_idx, c) in captures.iter().enumerate() {
                    let c_ty = c.ty.expect("spawn_thread capture has concrete value type");
                    let outer_local = self
                        .lookup_local(&c.name)
                        .expect("captured variable in scope");
                    if self.active_for_borrows.get(&outer_local).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot capture '{}' in `spawn_thread` while it is borrowed by a `for` loop",
                            self.err_prefix(), c.name
                        ));
                    }
                    let meta_mut_param = self.locals[outer_local.0].is_mut_param;
                    let syn_var = TypedExpr {
                        kind: TypedExprKind::Var {
                            name: c.name.clone(),
                            is_mut_param: meta_mut_param,
                        },
                        ty: c_ty,
                    };
                    let ir_cap_val = self.lower_expr(
                        &syn_var,
                        !c_ty.is_copy(),
                        pre,
                        post_writes,
                        temp_drops,
                    )?;
                    let field_name = format!("c_{}_{}", c.name, cap_idx);
                    spawn_args.push(IrThreadCaptureArg {
                        field_name: field_name.clone(),
                        value: ir_cap_val,
                        ty: c_ty,
                    });
                    lifted_caps.push((c.name.clone(), field_name, c_ty));
                }

                let fn_c_name = format!("__noor_thread_fn_{lifted_id}");
                let env_c_type = format!("__noor_thread_env_t_{lifted_id}");

                let mut th_body;
                let mut th_param_drop_flags = Vec::new();
                let mut th_capture_specs = Vec::with_capacity(lifted_caps.len());
                {
                    let mut th_ctx = self.child();

                    let mut cap_local_ids = Vec::with_capacity(lifted_caps.len());
                    for (orig_name, field_name, c_ty) in &lifted_caps {
                        let id = th_ctx.alloc_local(orig_name.clone(), *c_ty, false, false);
                        th_ctx.states.insert(id, InitState::Owned);
                        let local_c_name = th_ctx.locals[id.0].c_name.clone();
                        th_capture_specs.push((local_c_name, field_name.clone(), *c_ty));
                        cap_local_ids.push(id);
                    }

                    let (lowered_body, terminated) = th_ctx.lower_block(body, false)?;
                    th_body = lowered_body;
                    if !terminated {
                        let root_scope = th_ctx.scopes[0].clone();
                        let drops = th_ctx.emit_drops_for_locals(&root_scope);
                        th_body.extend(drops);
                    }

                    let mut active_flags: HashSet<String> = HashSet::new();
                    collect_active_flags(&th_body, &mut active_flags);
                    prune_unused_flags(&mut th_body, &active_flags);

                    for id in cap_local_ids {
                        for (fk, fname) in th_ctx.all_flag_decls_for_local(id) {
                            if active_flags.contains(&fname) {
                                th_param_drop_flags.push((fk, fname));
                            }
                        }
                    }
                    attach_let_and_arm_flags(&mut th_body, &th_ctx, &active_flags);
                }

                self.lifted_threads_out.push(IrLiftedThread {
                    id: lifted_id,
                    thread_id: *thread_id,
                    fn_c_name,
                    env_c_type,
                    return_type: *return_type,
                    captures: th_capture_specs,
                    body: th_body,
                    param_drop_flags: th_param_drop_flags,
                });

                *is_owned_rvalue = true;
                IrExprKind::SpawnThread {
                    lifted_id,
                    thread_id: *thread_id,
                    captures: spawn_args,
                }
            }

            TypedExprKind::ThreadJoin { thread } => {
                let ir_thread = self.lower_expr(thread, true, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = !ty.is_copy();
                IrExprKind::ThreadJoin {
                    thread: Box::new(ir_thread),
                }
            }

            TypedExprKind::ChannelNew { channel_id } => {
                *is_owned_rvalue = true;
                IrExprKind::ChannelNew {
                    channel_id: *channel_id,
                }
            }

            TypedExprKind::ChannelBounded { channel_id, cap } => {
                let ir_cap = self.lower_expr(cap, false, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::ChannelBounded {
                    channel_id: *channel_id,
                    cap: Box::new(ir_cap),
                }
            }

            TypedExprKind::ChannelSender { channel, sender_id } => {
                let ir_ch = self.lower_expr(channel, false, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::ChannelSender {
                    channel: Box::new(ir_ch),
                    sender_id: *sender_id,
                }
            }

            TypedExprKind::ChannelReceiver {
                channel,
                receiver_id,
            } => {
                let ir_ch = self.lower_expr(channel, false, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::ChannelReceiver {
                    channel: Box::new(ir_ch),
                    receiver_id: *receiver_id,
                }
            }

            TypedExprKind::ChannelSend { channel, val } => {
                let ir_ch = self.lower_expr(channel, false, pre, post_writes, temp_drops)?;
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                IrExprKind::ChannelSend {
                    channel: Box::new(ir_ch),
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::ChannelRecv {
                channel,
                option_enum,
                non_blocking,
            } => {
                let ir_ch = self.lower_expr(channel, false, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::ChannelRecv {
                    channel: Box::new(ir_ch),
                    option_enum: *option_enum,
                    non_blocking: *non_blocking,
                }
            }

            TypedExprKind::ChannelClose { channel } => IrExprKind::ChannelClose { channel: lb!(channel) },

            TypedExprKind::SenderSend { sender, val } => {
                let ir_tx = self.lower_expr(sender, false, pre, post_writes, temp_drops)?;
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                IrExprKind::SenderSend {
                    sender: Box::new(ir_tx),
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::SenderClose { sender } => IrExprKind::SenderClose { sender: lb!(sender) },

            TypedExprKind::ReceiverRecv {
                receiver,
                option_enum,
                non_blocking,
            } => {
                let ir_rx = self.lower_expr(receiver, false, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::ReceiverRecv {
                    receiver: Box::new(ir_rx),
                    option_enum: *option_enum,
                    non_blocking: *non_blocking,
                }
            }

            _ => unreachable!("lower_thread_channel_expr called on unexpected expr"),
        };
        Ok(kind)
    }

    fn lower_io_and_async_expr(
        &mut self,
        expr: &TypedExpr,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
        is_owned_rvalue: &mut bool,
    ) -> Result<IrExprKind, String> {
        macro_rules! lb {
            ($e:expr) => {
                Box::new(self.lower_expr($e, false, pre, post_writes, temp_drops)?)
            };
        }
        let kind = match &expr.kind {
            TypedExprKind::Print { arg } => IrExprKind::Print { arg: lb!(arg) },

            TypedExprKind::Println { arg } => IrExprKind::Println { arg: lb!(arg) },
            TypedExprKind::Assert { cond, msg } => {
                let ir_cond = self.lower_expr(cond, false, pre, post_writes, temp_drops)?;
                IrExprKind::Assert {
                    cond: Box::new(ir_cond),
                    msg: msg.clone(),
                }
            }

            TypedExprKind::StringWithCstr { s, callback } => {
                let ir_s = self.lower_expr(s, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::StringWithCstr {
                    s: Box::new(ir_s),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::StringWithBytes {
                s,
                callback,
                list_id,
            } => {
                let ir_s = self.lower_expr(s, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::StringWithBytes {
                    s: Box::new(ir_s),
                    callback: Box::new(ir_cb),
                    list_id: *list_id,
                }
            }

            TypedExprKind::ExternCall {
                name,
                args,
                arg_abis,
                ret_abi,
            } => {
                let mut ir_args = Vec::with_capacity(args.len());
                for a in args {
                    ir_args.push(self.lower_expr(a, false, pre, post_writes, temp_drops)?);
                }
                IrExprKind::ExternCall {
                    name: name.clone(),
                    args: ir_args,
                    arg_abis: arg_abis.clone(),
                    ret_abi: *ret_abi,
                }
            }

            TypedExprKind::Await { future, future_id } => {
                let ir_fut = self.lower_expr(future, true, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = self.type_needs_drop(expr.ty);
                IrExprKind::Await {
                    future: Box::new(ir_fut),
                    future_id: *future_id,
                }
            }

            TypedExprKind::BlockOn { future, future_id } => {
                let ir_fut = self.lower_expr(future, true, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = self.type_needs_drop(expr.ty);
                IrExprKind::BlockOn {
                    future: Box::new(ir_fut),
                    future_id: *future_id,
                }
            }

            TypedExprKind::YieldNow { future_id } => {
                *is_owned_rvalue = true;
                IrExprKind::YieldNow {
                    future_id: *future_id,
                }
            }

            TypedExprKind::SleepMs { ms, future_id } => {
                let ir_ms = self.lower_expr(ms, false, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::SleepMs {
                    ms: Box::new(ir_ms),
                    future_id: *future_id,
                }
            }

            TypedExprKind::JoinFutures {
                f1,
                f2,
                f1_id,
                f2_id,
                future_id,
            } => {
                let ir_f1 = self.lower_expr(f1, true, pre, post_writes, temp_drops)?;
                let ir_f2 = self.lower_expr(f2, true, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::JoinFutures {
                    f1: Box::new(ir_f1),
                    f2: Box::new(ir_f2),
                    f1_id: *f1_id,
                    f2_id: *f2_id,
                    future_id: *future_id,
                }
            }

            TypedExprKind::SelectFutures {
                f1,
                f2,
                f1_id,
                f2_id,
                future_id,
            } => {
                let ir_f1 = self.lower_expr(f1, true, pre, post_writes, temp_drops)?;
                let ir_f2 = self.lower_expr(f2, true, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = true;
                IrExprKind::SelectFutures {
                    f1: Box::new(ir_f1),
                    f2: Box::new(ir_f2),
                    f1_id: *f1_id,
                    f2_id: *f2_id,
                    future_id: *future_id,
                }
            }

            TypedExprKind::SpawnTask { future, future_id } => {
                let ir_fut = self.lower_expr(future, true, pre, post_writes, temp_drops)?;
                IrExprKind::SpawnTask {
                    future: Box::new(ir_fut),
                    future_id: *future_id,
                }
            }
            _ => unreachable!("lower_io_and_async_expr called on unexpected expr"),
        };
        Ok(kind)
    }

    fn lower_try_expr(
        &mut self,
        expr: &TypedExpr,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
        is_owned_rvalue: &mut bool,
    ) -> Result<IrExprKind, String> {
        let kind = match &expr.kind {
            TypedExprKind::TryResult {
                expr: inner,
                src_enum,
                dst_enum,
                ok_ty: _,
                err_ty: _,
            } => {
                let src_ty = Type::Enum(*src_enum);
                let consume_inner = self.type_needs_drop(src_ty);
                let ir_inner = self.lower_expr(inner, consume_inner, pre, post_writes, temp_drops)?;
                let tmp_name = self.next_temp_name("__noor_try");
                pre.push(IrStmt::Let {
                    local: LocalId(usize::MAX),
                    c_name: tmp_name.clone(),
                    ty: src_ty,
                    value: ir_inner,
                    drop_flags: Vec::new(),
                });
                let tmp_var = IrExpr {
                    kind: IrExprKind::Var {
                        c_name: tmp_name,
                        is_mut_param: false,
                    },
                    ty: src_ty,
                };
                let err_drops = self.collect_try_err_drops(temp_drops);
                let err_payload = IrExpr {
                    kind: IrExprKind::EnumVariantField {
                        expr: Box::new(tmp_var.clone()),
                        variant_idx: 1,
                        field_idx: 0,
                    },
                    ty: self.enums[src_enum.0].variants[1].fields[0],
                };
                let ret_err = IrExpr {
                    kind: IrExprKind::EnumLit {
                        enum_id: *dst_enum,
                        variant_idx: 1,
                        fields: vec![err_payload],
                    },
                    ty: Type::Enum(*dst_enum),
                };
                pre.push(IrStmt::If {
                    cond: IrExpr {
                        kind: IrExprKind::EnumVariantTagIs {
                            expr: Box::new(tmp_var.clone()),
                            tag: 1,
                        },
                        ty: Type::Bool,
                    },
                    then_body: vec![IrStmt::Return {
                        value: Some((ret_err, Type::Enum(*dst_enum))),
                        drops: err_drops,
                    }],
                    else_body: None,
                });
                *is_owned_rvalue = true;
                IrExprKind::EnumVariantField {
                    expr: Box::new(tmp_var),
                    variant_idx: 0,
                    field_idx: 0,
                }
            }

            TypedExprKind::TryOption {
                expr: inner,
                src_enum,
                dst_enum,
                some_ty: _,
            } => {
                let src_ty = Type::Enum(*src_enum);
                let consume_inner = self.type_needs_drop(src_ty);
                let ir_inner = self.lower_expr(inner, consume_inner, pre, post_writes, temp_drops)?;
                let tmp_name = self.next_temp_name("__noor_try");
                pre.push(IrStmt::Let {
                    local: LocalId(usize::MAX),
                    c_name: tmp_name.clone(),
                    ty: src_ty,
                    value: ir_inner,
                    drop_flags: Vec::new(),
                });
                let tmp_var = IrExpr {
                    kind: IrExprKind::Var {
                        c_name: tmp_name,
                        is_mut_param: false,
                    },
                    ty: src_ty,
                };
                let err_drops = self.collect_try_err_drops(temp_drops);
                let ret_none = IrExpr {
                    kind: IrExprKind::EnumLit {
                        enum_id: *dst_enum,
                        variant_idx: 1,
                        fields: Vec::new(),
                    },
                    ty: Type::Enum(*dst_enum),
                };
                pre.push(IrStmt::If {
                    cond: IrExpr {
                        kind: IrExprKind::EnumVariantTagIs {
                            expr: Box::new(tmp_var.clone()),
                            tag: 1,
                        },
                        ty: Type::Bool,
                    },
                    then_body: vec![IrStmt::Return {
                        value: Some((ret_none, Type::Enum(*dst_enum))),
                        drops: err_drops,
                    }],
                    else_body: None,
                });
                *is_owned_rvalue = true;
                IrExprKind::EnumVariantField {
                    expr: Box::new(tmp_var),
                    variant_idx: 0,
                    field_idx: 0,
                }
            }
            _ => unreachable!("lower_try_expr called on unexpected expr"),
        };
        Ok(kind)
    }

    fn lower_dyn_and_closure_expr(
        &mut self,
        expr: &TypedExpr,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
        is_owned_rvalue: &mut bool,
    ) -> Result<IrExprKind, String> {
        let ty = expr.ty;
        let kind = match &expr.kind {
            TypedExprKind::DynCoerce {
                dyn_id,
                vtable_idx,
                expr,
            } => {
                let mut ir_inner = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                if *vtable_idx != usize::MAX
                    && !matches!(
                        ir_inner.kind,
                        IrExprKind::Var { .. }
                            | IrExprKind::FieldAccess { .. }
                            | IrExprKind::Index { .. }
                    )
                {
                    let tmp = self.next_temp_name("__noor_dyn_val");
                    pre.push(IrStmt::Let {
                        local: LocalId(usize::MAX),
                        c_name: tmp.clone(),
                        ty: ir_inner.ty,
                        value: ir_inner,
                        drop_flags: Vec::new(),
                    });
                    ir_inner = IrExpr {
                        kind: IrExprKind::Var {
                            c_name: tmp,
                            is_mut_param: false,
                        },
                        ty: expr.ty,
                    };
                }
                IrExprKind::DynCoerce {
                    dyn_id: *dyn_id,
                    vtable_idx: *vtable_idx,
                    expr: Box::new(ir_inner),
                }
            }
            TypedExprKind::BoxDynNew {
                dyn_id,
                vtable_idx,
                expr,
            } => {
                let ir_inner = self.lower_expr(
                    expr,
                    !expr.ty.is_copy(),
                    pre,
                    post_writes,
                    temp_drops,
                )?;
                *is_owned_rvalue = true;
                IrExprKind::BoxDynNew {
                    dyn_id: *dyn_id,
                    vtable_idx: *vtable_idx,
                    expr: Box::new(ir_inner),
                }
            }
            TypedExprKind::DynMethodCall {
                dyn_id,
                method_idx,
                receiver,
                args,
            } => {
                let ir_recv = self.lower_expr(receiver, false, pre, post_writes, temp_drops)?;
                let ir_args = self.lower_call_args(args, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = self.type_needs_drop(ty);
                IrExprKind::DynMethodCall {
                    dyn_id: *dyn_id,
                    method_idx: *method_idx,
                    receiver: Box::new(ir_recv),
                    args: ir_args,
                }
            }
            TypedExprKind::ClosureNew {
                closure_id,
                params,
                captures,
                body,
                return_type,
            } => {
                let lifted_id = *self.next_closure_id;
                *self.next_closure_id += 1;

                let mut cap_args = Vec::with_capacity(captures.len());
                let mut lifted_caps = Vec::with_capacity(captures.len());
                for (cap_idx, c) in captures.iter().enumerate() {
                    let c_ty = c.ty.expect("closure capture has concrete value type");
                    let outer_local = self
                        .lookup_local(&c.name)
                        .expect("captured variable in scope");
                    if self.active_for_borrows.get(&outer_local).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot capture '{}' in `move fun` while it is borrowed by a `for` loop",
                            self.err_prefix(),
                            c.name
                        ));
                    }
                    let meta_mut_param = self.locals[outer_local.0].is_mut_param;
                    let syn_var = TypedExpr {
                        kind: TypedExprKind::Var {
                            name: c.name.clone(),
                            is_mut_param: meta_mut_param,
                        },
                        ty: c_ty,
                    };
                    let ir_cap_val = self.lower_expr(
                        &syn_var,
                        !c_ty.is_copy(),
                        pre,
                        post_writes,
                        temp_drops,
                    )?;
                    let field_name = format!("c_{}_{}", c.name, cap_idx);
                    cap_args.push(IrThreadCaptureArg {
                        field_name: field_name.clone(),
                        value: ir_cap_val,
                        ty: c_ty,
                    });
                    lifted_caps.push((c.name.clone(), field_name, c_ty));
                }

                let fn_c_name = format!("__noor_clos_fn_{lifted_id}");
                let drop_c_name = format!("__noor_clos_drop_{lifted_id}");
                let env_c_type = format!("__noor_clos_env_t_{lifted_id}");

                let mut cl_body;
                let mut cl_params = Vec::with_capacity(params.len());
                let mut cl_param_drop_flags = Vec::new();
                let mut cl_capture_specs = Vec::with_capacity(lifted_caps.len());
                {
                    let mut cl_ctx = self.child();
                    let mut move_param_ids = Vec::new();
                    for p in params {
                        let is_borrowed = p.mode != ParamMode::Move;
                        let is_mut_param = p.mode == ParamMode::Mut;
                        let id = cl_ctx.alloc_local(p.name.clone(), p.ty, is_borrowed, is_mut_param);
                        let c_name = cl_ctx.locals[id.0].c_name.clone();
                        if !is_borrowed {
                            cl_ctx.states.insert(id, InitState::Owned);
                            move_param_ids.push(id);
                        }
                        cl_params.push(IrParam::Value {
                            local: id,
                            mode: p.mode,
                            c_name,
                            ty: p.ty,
                        });
                    }
                    for (orig_name, field_name, c_ty) in &lifted_caps {
                        // Captured values live in the heap env across multiple calls,
                        // so inside the call body they are borrowed `in` bindings and
                        // dropped only once in `drop_fn(env)`.
                        let id = cl_ctx.alloc_local(orig_name.clone(), *c_ty, true, false);
                        let local_c_name = cl_ctx.locals[id.0].c_name.clone();
                        cl_capture_specs.push((local_c_name, field_name.clone(), *c_ty));
                    }

                    let (lowered_body, terminated) = cl_ctx.lower_block(body, false)?;
                    cl_body = lowered_body;
                    if !terminated {
                        let root_scope = cl_ctx.scopes[0].clone();
                        let drops = cl_ctx.emit_drops_for_locals(&root_scope);
                        cl_body.extend(drops);
                    }

                    let mut active_flags: HashSet<String> = HashSet::new();
                    collect_active_flags(&cl_body, &mut active_flags);
                    prune_unused_flags(&mut cl_body, &active_flags);

                    for id in move_param_ids {
                        for (fk, fname) in cl_ctx.all_flag_decls_for_local(id) {
                            if active_flags.contains(&fname) {
                                cl_param_drop_flags.push((fk, fname));
                            }
                        }
                    }
                    attach_let_and_arm_flags(&mut cl_body, &cl_ctx, &active_flags);
                }

                self.lifted_closures_out.push(IrLiftedClosure {
                    id: lifted_id,
                    closure_id: *closure_id,
                    fn_c_name,
                    drop_c_name,
                    env_c_type,
                    params: cl_params,
                    return_type: *return_type,
                    captures: cl_capture_specs,
                    body: cl_body,
                    param_drop_flags: cl_param_drop_flags,
                });

                *is_owned_rvalue = true;
                IrExprKind::ClosureNew {
                    lifted_id,
                    closure_id: *closure_id,
                    captures: cap_args,
                }
            }
            TypedExprKind::ClosureCall {
                callee,
                closure_id,
                args,
            } => {
                let ir_callee = self.lower_expr(callee, false, pre, post_writes, temp_drops)?;
                let ir_args = self.lower_call_args(args, pre, post_writes, temp_drops)?;
                *is_owned_rvalue = self.type_needs_drop(ty);
                IrExprKind::ClosureCall {
                    callee: Box::new(ir_callee),
                    closure_id: *closure_id,
                    args: ir_args,
                }
            }
            _ => unreachable!("lower_dyn_and_closure_expr called on unexpected expr"),
        };
        Ok(kind)
    }
}
