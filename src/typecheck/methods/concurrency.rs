use super::super::*;

impl<'a, 'b> FuncChecker<'a, 'b> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_concurrency_instance_method(
        &mut self,
        receiver: &Expr,
        typed_receiver: TypedExpr,
        target_ty: Type,
        target_name: &str,
        method: &str,
        method_type_args: &[TypeRef],
        args: &[ast::CallArg],
        span: Span,
    ) -> Result<TypedExpr, String> {
        if let Type::Shared(sid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Shared.{method}` does not take generic type arguments"),
                ));
            }
            let elem_ty = self.mono.mono_shares[sid.0].elem_ty;
            let weak_id = self.mono.mono_shares[sid.0].weak_id;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "downgrade" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.downgrade` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedDowngrade {
                            expr: Box::new(typed_receiver),
                            weak_id,
                        },
                        ty: Type::Weak(weak_id),
                    });
                }
                "strong_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.strong_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedStrongCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "weak_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.weak_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedWeakCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "get" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.get` expects 0 arguments"));
                    }
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "cannot copy non-Copy '{}' out of `Shared`; use `.with(|v| ...)` instead",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedGet {
                            expr: Box::new(typed_receiver),
                        },
                        ty: elem_ty,
                    });
                }
                "with" => {
                    let self_place = extract_place(receiver).map(|place| PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with"),
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedWith {
                            shared: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Weak<T>` methods.
        if let Type::Weak(wid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Weak.{method}` does not take generic type arguments"),
                ));
            }
            let shared_id = self.mono.mono_weaks[wid.0].shared_id;
            let shared_ty = Type::Shared(shared_id);
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "upgrade" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.upgrade` expects 0 arguments"));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[shared_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::WeakUpgrade {
                            weak: Box::new(typed_receiver),
                            shared_id,
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "strong_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.strong_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::WeakStrongCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "weak_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.weak_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::WeakWeakCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Mutex<T>` methods.
        if let Type::Mutex(mid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Mutex.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_mutexes[mid.0].elem_ty;
            match method {
                "lock" => {
                    let self_place = extract_place(receiver).map(|place| PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    if let Some(p) = self_place.as_ref().and_then(|pa| pa.place.as_ref()) {
                        self.record_place_access(p, true, receiver.span, format_place_or_expr(receiver))?;
                    }
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.lock"),
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MutexLock {
                            mutex: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "get" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Mutex.get` expects 0 arguments"));
                    }
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "cannot copy non-Copy '{}' out of `Mutex`; use `.lock(|mut v| ...)`",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MutexGet {
                            expr: Box::new(typed_receiver),
                        },
                        ty: elem_ty,
                    });
                }
                "clone" => {
                    return Err(err(
                        span,
                        "cannot clone `Mutex`; wrap it in `Shared<Mutex<T>>` instead",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `RwLock<T>` methods.
        if let Type::RwLock(rid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`RwLock.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_rwlocks[rid.0].elem_ty;
            match method {
                "read" | "write" => {
                    let is_write = method == "write";
                    let self_place = extract_place(receiver).map(|place| PlaceArg {
                        group: 0,
                        is_mut: is_write,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    if let Some(p) = self_place.as_ref().and_then(|pa| pa.place.as_ref()) {
                        self.record_place_access(p, is_write, receiver.span, format_place_or_expr(receiver))?;
                    }
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: if is_write { ParamMode::Mut } else { ParamMode::In },
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.{method}"),
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let kind = if is_write {
                        TypedExprKind::RwLockWrite {
                            rwlock: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        }
                    } else {
                        TypedExprKind::RwLockRead {
                            rwlock: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        }
                    };
                    return Ok(TypedExpr {
                        kind,
                        ty: Type::Void,
                    });
                }
                "get" => {
                    if !args.is_empty() {
                        return Err(err(span, "`RwLock.get` expects 0 arguments"));
                    }
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "cannot copy non-Copy '{}' out of `RwLock`; use `.read(|v| ...)`",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::RwLockGet {
                            expr: Box::new(typed_receiver),
                        },
                        ty: elem_ty,
                    });
                }
                "clone" => {
                    return Err(err(
                        span,
                        "cannot clone `RwLock`; wrap it in `Shared<RwLock<T>>` instead",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Thread<T>` methods.
        if let Type::Thread(tid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Thread.{method}` does not take generic type arguments")));
            }
            let ret_ty = self.mono.mono_threads[tid.0].ret_ty;
            match method {
                "join" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Thread.join` expects 0 arguments"));
                    }
                    if self.sig.is_async {
                        return Err(err(
                            span,
                            "cannot call blocking `Thread.join()` inside `task fun`; join OS threads outside the async executor",
                        ));
                    }
                    if let Some(p) = extract_place(receiver) {
                        self.record_place_access(&p, true, receiver.span, format_place_or_expr(receiver))?;
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ThreadJoin {
                            thread: Box::new(typed_receiver),
                        },
                        ty: ret_ty,
                    });
                }
                "clone" => {
                    return Err(err(span, "cannot clone `Thread` join handle"));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Channel<T>` methods.
        if let Type::Channel(cid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Channel.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_channels[cid.0].elem_ty;
            let sender_id = self.mono.mono_channels[cid.0].sender_id;
            let receiver_id = self.mono.mono_channels[cid.0].receiver_id;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "sender" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.sender` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelSender {
                            channel: Box::new(typed_receiver),
                            sender_id,
                        },
                        ty: Type::Sender(sender_id),
                    });
                }
                "receiver" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.receiver` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelReceiver {
                            channel: Box::new(typed_receiver),
                            receiver_id,
                        },
                        ty: Type::Receiver(receiver_id),
                    });
                }
                "send" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.send"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "val".to_string(),
                            ty: elem_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelSend {
                            channel: Box::new(typed_receiver),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "recv" | "try_recv" => {
                    let non_blocking = method == "try_recv";
                    if !args.is_empty() {
                        return Err(err(span, &format!("`Channel.{method}` expects 0 arguments")));
                    }
                    if !non_blocking && self.sig.is_async {
                        return Err(err(
                            span,
                            "cannot call blocking `Channel.recv()` inside `task fun`; use `.try_recv()` with `wait Task.yield_now()` or receive outside `Task.run`",
                        ));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelRecv {
                            channel: Box::new(typed_receiver),
                            option_enum: opt_eid,
                            non_blocking,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "close" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.close` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelClose {
                            channel: Box::new(typed_receiver),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Sender<T>` methods.
        if let Type::Sender(sid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Sender.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_senders[sid.0].elem_ty;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Sender.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "send" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.send"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "val".to_string(),
                            ty: elem_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SenderSend {
                            sender: Box::new(typed_receiver),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "close" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Sender.close` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SenderClose {
                            sender: Box::new(typed_receiver),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Receiver<T>` methods.
        if let Type::Receiver(rid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Receiver.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_receivers[rid.0].elem_ty;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Receiver.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "recv" | "try_recv" => {
                    let non_blocking = method == "try_recv";
                    if !args.is_empty() {
                        return Err(err(span, &format!("`Receiver.{method}` expects 0 arguments")));
                    }
                    if !non_blocking && self.sig.is_async {
                        return Err(err(
                            span,
                            "cannot call blocking `Receiver.recv()` inside `task fun`; use `.try_recv()` with `wait Task.yield_now()` or receive outside `Task.run`",
                        ));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ReceiverRecv {
                            receiver: Box::new(typed_receiver),
                            option_enum: opt_eid,
                            non_blocking,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }
        unreachable!("check_concurrency_instance_method called for non-concurrency type")
    }
}
