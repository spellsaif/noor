use super::*;

impl<'a> MonoCtx<'a> {
    pub(in crate::typecheck) fn topo_sort_decls(&self) -> Result<Vec<TypeDecl>, String> {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Visit {
            Unvisited,
            Visiting,
            Done,
        }

        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        enum Node {
            Struct(usize),
            Enum(usize),
            List(usize),
            Map(usize),
            Pool(usize),
            Shared(usize),
            Weak(usize),
            Mutex(usize),
            RwLock(usize),
            Thread(usize),
            Channel(usize),
            Sender(usize),
            Receiver(usize),
            Future(usize),
            DynTrait(usize),
            BoxClosure(usize),
        }

        fn dfs(
            node: Node,
            structs: &[MonoStructDef],
            enums: &[MonoEnumDef],
            state: &mut HashMap<Node, Visit>,
            order: &mut Vec<TypeDecl>,
        ) -> Result<(), String> {
            match state.get(&node).copied().unwrap_or(Visit::Unvisited) {
                Visit::Done => return Ok(()),
                Visit::Visiting => {
                    let name = match node {
                        Node::Struct(i) => structs[i].display_name.as_str(),
                        Node::Enum(i) => enums[i].display_name.as_str(),
                        Node::List(_) => "List",
                        Node::Map(_) => "Map",
                        Node::Pool(_) => "Pool",
                        Node::Shared(_) => "Shared",
                        Node::Weak(_) => "Weak",
                        Node::Mutex(_) => "Mutex",
                        Node::RwLock(_) => "RwLock",
                        Node::Thread(_) => "Thread",
                        Node::Channel(_) => "Channel",
                        Node::Sender(_) => "Sender",
                        Node::Receiver(_) => "Receiver",
                        Node::Future(_) => "Task",
                        Node::DynTrait(_) => "dyn",
                        Node::BoxClosure(_) => "Box<fun>",
                    };
                    return Err(format!(
                        "recursive type definition '{name}' has infinite size by value"
                    ));
                }
                Visit::Unvisited => {}
            }

            state.insert(node, Visit::Visiting);
            match node {
                Node::Struct(i) => {
                    for f in &structs[i].fields {
                        match f.ty {
                            Type::Struct(sid) => dfs(Node::Struct(sid.0), structs, enums, state, order)?,
                            Type::Enum(eid) => dfs(Node::Enum(eid.0), structs, enums, state, order)?,
                            Type::List(lid) => dfs(Node::List(lid.0), structs, enums, state, order)?,
                            Type::Map(mid) => dfs(Node::Map(mid.0), structs, enums, state, order)?,
                            Type::Pool(pid) => dfs(Node::Pool(pid.0), structs, enums, state, order)?,
                            Type::Shared(sc) => dfs(Node::Shared(sc.0), structs, enums, state, order)?,
                            Type::Weak(wc) => dfs(Node::Weak(wc.0), structs, enums, state, order)?,
                            Type::Mutex(mc) => dfs(Node::Mutex(mc.0), structs, enums, state, order)?,
                            Type::RwLock(rc) => dfs(Node::RwLock(rc.0), structs, enums, state, order)?,
                            Type::Thread(tc) => dfs(Node::Thread(tc.0), structs, enums, state, order)?,
                            Type::Channel(cc) => dfs(Node::Channel(cc.0), structs, enums, state, order)?,
                            Type::Sender(sc) => dfs(Node::Sender(sc.0), structs, enums, state, order)?,
                            Type::Receiver(rc) => dfs(Node::Receiver(rc.0), structs, enums, state, order)?,
                            Type::Future(fc) => dfs(Node::Future(fc.0), structs, enums, state, order)?,
                            Type::DynTrait(dt) | Type::BoxDynTrait(dt) => dfs(Node::DynTrait(dt.0), structs, enums, state, order)?,
                            Type::BoxClosure(bc) => dfs(Node::BoxClosure(bc.0), structs, enums, state, order)?,
                            _ => {}
                        }
                    }
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Struct(StructId(i)));
                }
                Node::Enum(i) => {
                    for v in &enums[i].variants {
                        for &ty in &v.fields {
                            match ty {
                                Type::Struct(sid) => {
                                    dfs(Node::Struct(sid.0), structs, enums, state, order)?
                                }
                                Type::Enum(eid) => {
                                    dfs(Node::Enum(eid.0), structs, enums, state, order)?
                                }
                                Type::List(lid) => {
                                    dfs(Node::List(lid.0), structs, enums, state, order)?
                                }
                                Type::Map(mid) => {
                                    dfs(Node::Map(mid.0), structs, enums, state, order)?
                                }
                                Type::Pool(pid) => {
                                    dfs(Node::Pool(pid.0), structs, enums, state, order)?
                                }
                                Type::Shared(sc) => {
                                    dfs(Node::Shared(sc.0), structs, enums, state, order)?
                                }
                                Type::Weak(wc) => {
                                    dfs(Node::Weak(wc.0), structs, enums, state, order)?
                                }
                                Type::Mutex(mc) => {
                                    dfs(Node::Mutex(mc.0), structs, enums, state, order)?
                                }
                                Type::RwLock(rc) => {
                                    dfs(Node::RwLock(rc.0), structs, enums, state, order)?
                                }
                                Type::Thread(tc) => {
                                    dfs(Node::Thread(tc.0), structs, enums, state, order)?
                                }
                                Type::Channel(cc) => {
                                    dfs(Node::Channel(cc.0), structs, enums, state, order)?
                                }
                                Type::Sender(sc) => {
                                    dfs(Node::Sender(sc.0), structs, enums, state, order)?
                                }
                                Type::Receiver(rc) => {
                                    dfs(Node::Receiver(rc.0), structs, enums, state, order)?
                                }
                                Type::Future(fc) => {
                                    dfs(Node::Future(fc.0), structs, enums, state, order)?
                                }
                                Type::DynTrait(dt) | Type::BoxDynTrait(dt) => {
                                    dfs(Node::DynTrait(dt.0), structs, enums, state, order)?
                                }
                                Type::BoxClosure(bc) => {
                                    dfs(Node::BoxClosure(bc.0), structs, enums, state, order)?
                                }
                                _ => {}
                            }
                        }
                    }
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Enum(EnumId(i)));
                }
                Node::List(i) => {
                    // List<T> holds a heap pointer `T*`, so it has no value-size cycle with `T`.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::List(ListId(i)));
                }
                Node::Map(i) => {
                    // Map<K, V> holds a heap pointer `Slot*`, so it has no value-size cycle with K or V.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Map(MapId(i)));
                }
                Node::Pool(i) => {
                    // Pool<T> holds heap pointers (`slots`, `values`, `dense_to_slot`), so no value-size cycle.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Pool(PoolId(i)));
                }
                Node::Shared(i) => {
                    // Shared<T> holds a heap pointer `Ctrl*`, so it has no value-size cycle.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Shared(SharedId(i)));
                }
                Node::Weak(i) => {
                    // Weak<T> holds a heap pointer `Ctrl*`, so it has no value-size cycle.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Weak(WeakId(i)));
                }
                Node::Mutex(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Mutex(MutexId(i)));
                }
                Node::RwLock(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::RwLock(RwLockId(i)));
                }
                Node::Thread(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Thread(ThreadId(i)));
                }
                Node::Channel(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Channel(ChannelId(i)));
                }
                Node::Sender(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Sender(SenderId(i)));
                }
                Node::Receiver(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Receiver(ReceiverId(i)));
                }
                Node::Future(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Future(FutureId(i)));
                }
                Node::DynTrait(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::DynTrait(DynTraitId(i)));
                }
                Node::BoxClosure(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::BoxClosure(BoxClosureId(i)));
                }
            }
            Ok(())
        }

        let mut state = HashMap::new();
        let mut order = Vec::with_capacity(
            self.mono_structs.len()
                + self.mono_enums.len()
                + self.mono_lists.len()
                + self.mono_maps.len()
                + self.mono_pools.len()
                + self.mono_shares.len()
                + self.mono_weaks.len()
                + self.mono_mutexes.len()
                + self.mono_rwlocks.len()
                + self.mono_threads.len()
                + self.mono_channels.len()
                + self.mono_senders.len()
                + self.mono_receivers.len(),
        );
        for i in 0..self.mono_lists.len() {
            dfs(
                Node::List(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_maps.len() {
            dfs(
                Node::Map(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_pools.len() {
            dfs(
                Node::Pool(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_shares.len() {
            dfs(
                Node::Shared(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_weaks.len() {
            dfs(
                Node::Weak(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_mutexes.len() {
            dfs(Node::Mutex(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_rwlocks.len() {
            dfs(Node::RwLock(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_threads.len() {
            dfs(Node::Thread(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_channels.len() {
            dfs(Node::Channel(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_senders.len() {
            dfs(Node::Sender(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_receivers.len() {
            dfs(Node::Receiver(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_dyn_traits.len() {
            dfs(Node::DynTrait(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_box_closures.len() {
            dfs(Node::BoxClosure(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_structs.len() {
            dfs(
                Node::Struct(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_enums.len() {
            dfs(
                Node::Enum(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        Ok(order)
    }

    pub(in crate::typecheck) fn compute_shared_cycle_warnings(&self) -> Vec<String> {
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        enum CycleNode {
            Struct(usize),
            Enum(usize),
            List(usize),
            Map(usize),
            Pool(usize),
            Shared(usize),
            Mutex(usize),
            RwLock(usize),
            Channel(usize),
            Sender(usize),
            Receiver(usize),
        }

        let strong_target = |ty: Type| -> Option<CycleNode> {
            match ty {
                Type::Struct(sid) => Some(CycleNode::Struct(sid.0)),
                Type::Enum(eid) => Some(CycleNode::Enum(eid.0)),
                Type::List(lid) => Some(CycleNode::List(lid.0)),
                Type::Map(mid) => Some(CycleNode::Map(mid.0)),
                Type::Pool(pid) => Some(CycleNode::Pool(pid.0)),
                Type::Shared(sc) => Some(CycleNode::Shared(sc.0)),
                Type::Mutex(mc) => Some(CycleNode::Mutex(mc.0)),
                Type::RwLock(rc) => Some(CycleNode::RwLock(rc.0)),
                Type::Channel(cc) => Some(CycleNode::Channel(cc.0)),
                Type::Sender(sc) => Some(CycleNode::Sender(sc.0)),
                Type::Receiver(rc) => Some(CycleNode::Receiver(rc.0)),
                // `Weak<T>`, `Handle<T>`, and `ArenaRef<T>` are non-owning and break strong cycles.
                _ => None,
            }
        };

        let mut nodes = Vec::new();
        let mut node_idx = HashMap::new();
        let mut push_node = |n: CycleNode| {
            let id = nodes.len();
            nodes.push(n);
            node_idx.insert(n, id);
        };
        for i in 0..self.mono_structs.len() {
            push_node(CycleNode::Struct(i));
        }
        for i in 0..self.mono_enums.len() {
            push_node(CycleNode::Enum(i));
        }
        for i in 0..self.mono_lists.len() {
            push_node(CycleNode::List(i));
        }
        for i in 0..self.mono_maps.len() {
            push_node(CycleNode::Map(i));
        }
        for i in 0..self.mono_pools.len() {
            push_node(CycleNode::Pool(i));
        }
        for i in 0..self.mono_shares.len() {
            push_node(CycleNode::Shared(i));
        }
        for i in 0..self.mono_mutexes.len() {
            push_node(CycleNode::Mutex(i));
        }
        for i in 0..self.mono_rwlocks.len() {
            push_node(CycleNode::RwLock(i));
        }
        for i in 0..self.mono_channels.len() {
            push_node(CycleNode::Channel(i));
        }
        for i in 0..self.mono_senders.len() {
            push_node(CycleNode::Sender(i));
        }
        for i in 0..self.mono_receivers.len() {
            push_node(CycleNode::Receiver(i));
        }

        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        for (u, &node) in nodes.iter().enumerate() {
            let mut add_edge = |ty: Type| {
                if let Some(target) = strong_target(ty)
                    && let Some(&v) = node_idx.get(&target)
                        && !adj[u].contains(&v) {
                            adj[u].push(v);
                        }
            };
            match node {
                CycleNode::Struct(i) => {
                    for f in &self.mono_structs[i].fields {
                        add_edge(f.ty);
                    }
                }
                CycleNode::Enum(i) => {
                    for v in &self.mono_enums[i].variants {
                        for &ty in &v.fields {
                            add_edge(ty);
                        }
                    }
                }
                CycleNode::List(i) => add_edge(self.mono_lists[i].elem_ty),
                CycleNode::Map(i) => {
                    add_edge(self.mono_maps[i].key_ty);
                    add_edge(self.mono_maps[i].val_ty);
                }
                CycleNode::Pool(i) => add_edge(self.mono_pools[i].elem_ty),
                CycleNode::Shared(i) => add_edge(self.mono_shares[i].elem_ty),
                CycleNode::Mutex(i) => add_edge(self.mono_mutexes[i].elem_ty),
                CycleNode::RwLock(i) => add_edge(self.mono_rwlocks[i].elem_ty),
                CycleNode::Channel(i) => add_edge(self.mono_channels[i].elem_ty),
                CycleNode::Sender(i) => add_edge(self.mono_senders[i].elem_ty),
                CycleNode::Receiver(i) => add_edge(self.mono_receivers[i].elem_ty),
            }
        }

        struct Tarjan<'a> {
            adj: &'a [Vec<usize>],
            next_index: usize,
            index: Vec<Option<usize>>,
            lowlink: Vec<usize>,
            on_stack: Vec<bool>,
            stack: Vec<usize>,
            sccs: Vec<Vec<usize>>,
        }

        impl<'a> Tarjan<'a> {
            fn strongconnect(&mut self, v: usize) {
                let idx = self.next_index;
                self.next_index += 1;
                self.index[v] = Some(idx);
                self.lowlink[v] = idx;
                self.stack.push(v);
                self.on_stack[v] = true;

                for &w in &self.adj[v] {
                    if self.index[w].is_none() {
                        self.strongconnect(w);
                        self.lowlink[v] = self.lowlink[v].min(self.lowlink[w]);
                    } else if self.on_stack[w] {
                        let w_idx = self.index[w].expect("visited node index");
                        self.lowlink[v] = self.lowlink[v].min(w_idx);
                    }
                }

                if self.lowlink[v] == idx {
                    let mut scc = Vec::new();
                    while let Some(w) = self.stack.pop() {
                        self.on_stack[w] = false;
                        scc.push(w);
                        if w == v {
                            break;
                        }
                    }
                    self.sccs.push(scc);
                }
            }
        }

        let mut tarjan = Tarjan {
            adj: &adj,
            next_index: 0,
            index: vec![None; nodes.len()],
            lowlink: vec![0; nodes.len()],
            on_stack: vec![false; nodes.len()],
            stack: Vec::new(),
            sccs: Vec::new(),
        };
        for v in 0..nodes.len() {
            if tarjan.index[v].is_none() {
                tarjan.strongconnect(v);
            }
        }

        let node_name = |node: CycleNode| -> String {
            match node {
                CycleNode::Struct(i) => self.mono_structs[i].display_name.clone(),
                CycleNode::Enum(i) => self.mono_enums[i].display_name.clone(),
                CycleNode::List(i) => self.mono_lists[i].display_name.clone(),
                CycleNode::Map(i) => self.mono_maps[i].display_name.clone(),
                CycleNode::Pool(i) => self.mono_pools[i].display_name.clone(),
                CycleNode::Shared(i) => self.mono_shares[i].display_name.clone(),
                CycleNode::Mutex(i) => self.mono_mutexes[i].display_name.clone(),
                CycleNode::RwLock(i) => self.mono_rwlocks[i].display_name.clone(),
                CycleNode::Channel(i) => self.mono_channels[i].display_name.clone(),
                CycleNode::Sender(i) => self.mono_senders[i].display_name.clone(),
                CycleNode::Receiver(i) => self.mono_receivers[i].display_name.clone(),
            }
        };

        let mut warnings = Vec::new();
        for mut scc in tarjan.sccs {
            let is_cycle = scc.len() > 1 || (scc.len() == 1 && adj[scc[0]].contains(&scc[0]));
            let involves_shared = scc
                .iter()
                .any(|&idx| matches!(nodes[idx], CycleNode::Shared(_)));
            if is_cycle && involves_shared {
                scc.sort_unstable();
                let involved: Vec<String> = scc.iter().map(|&idx| node_name(nodes[idx])).collect();
                warnings.push(format!(
                    "potential strong reference cycle involving Shared types: {}; break strong cycles with Weak<T> or Pool<T>/Handle<T> to avoid memory leaks",
                    involved.join(", ")
                ));
            }
        }
        warnings
    }

    pub(in crate::typecheck) fn unify_type_ref(
        &mut self,
        pattern: &TypeRef,
        concrete: Type,
        generic_names: &HashSet<&str>,
        inferred: &mut HashMap<String, Type>,
        outer_env: &HashMap<String, Type>,
    ) -> Result<(), String> {
        let Some((pat_name, pat_args)) = pattern.as_named() else {
            return Ok(());
        };
        if generic_names.contains(pat_name) && pat_args.is_empty() {
            if let Some(&existing) = inferred.get(pat_name) {
                if existing != concrete {
                    return Err(err(
                        pattern.span,
                        &format!(
                            "conflicting inferred types for generic parameter '{}': {} vs {}",
                            pat_name,
                            self.format_type(existing),
                            self.format_type(concrete)
                        ),
                    ));
                }
            } else {
                inferred.insert(pat_name.to_string(), concrete);
            }
            return Ok(());
        }

        match (pat_name, concrete) {
            ("Int" | "Int64", Type::Int)
            | ("Int32", Type::Int32)
            | ("Int16", Type::Int16)
            | ("Int8", Type::Int8)
            | ("UInt64", Type::UInt64)
            | ("UInt32", Type::UInt32)
            | ("UInt16", Type::UInt16)
            | ("UInt8", Type::UInt8)
            | ("Float" | "Float64", Type::Float)
            | ("Float32", Type::Float32)
            | ("Bool", Type::Bool)
            | ("String", Type::String)
            | ("Span", Type::Span)
            | ("Ptr", Type::Ptr)
            | ("File", Type::File)
            | ("AtomicInt", Type::AtomicInt)
            | ("AtomicBool", Type::AtomicBool)
            | ("Arena", Type::Arena) => Ok(()),
            ("List", Type::List(lid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_lists[lid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Map", Type::Map(mid)) => {
                if pat_args.len() == 2 {
                    let key_ty = self.mono_maps[mid.0].key_ty;
                    let val_ty = self.mono_maps[mid.0].val_ty;
                    self.unify_type_ref(&pat_args[0], key_ty, generic_names, inferred, outer_env)?;
                    self.unify_type_ref(&pat_args[1], val_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Handle", Type::Handle(hid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_handles[hid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Pool", Type::Pool(pid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_pools[pid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("ArenaRef", Type::ArenaRef(rid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_arena_refs[rid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Shared", Type::Shared(sid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_shares[sid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Weak", Type::Weak(wid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_weaks[wid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Mutex", Type::Mutex(mid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_mutexes[mid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("RwLock", Type::RwLock(rid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_rwlocks[rid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Thread", Type::Thread(tid)) => {
                if pat_args.len() == 1 {
                    let ret_ty = self.mono_threads[tid.0].ret_ty;
                    self.unify_type_ref(&pat_args[0], ret_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Channel", Type::Channel(cid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_channels[cid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Sender", Type::Sender(sid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_senders[sid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Receiver", Type::Receiver(rid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_receivers[rid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            (name, Type::Struct(sid)) if self.struct_defs.contains_key(name) => {
                let (raw_name, conc_args) = self
                    .struct_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == sid).then(|| (n.clone(), a.clone())))
                    .expect("struct in cache");
                if raw_name == name && pat_args.len() == conc_args.len() {
                    for (pa, &ca) in pat_args.iter().zip(conc_args.iter()) {
                        self.unify_type_ref(pa, ca, generic_names, inferred, outer_env)?;
                    }
                }
                Ok(())
            }
            (name, Type::Enum(eid)) if self.enum_defs.contains_key(name) => {
                let (raw_name, conc_args) = self
                    .enum_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                    .expect("enum in cache");
                if raw_name == name && pat_args.len() == conc_args.len() {
                    for (pa, &ca) in pat_args.iter().zip(conc_args.iter()) {
                        self.unify_type_ref(pa, ca, generic_names, inferred, outer_env)?;
                    }
                }
                Ok(())
            }
            _ => {
                let _ = outer_env;
                Ok(())
            }
        }
    }
}
