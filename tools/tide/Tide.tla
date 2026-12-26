---------------------------- MODULE Tide -----------------------------
EXTENDS Naturals, FiniteSets, TLC
CONSTANTS Mode, Fault, A, G, C, N, K
ASSUME /\ A > 0 /\ G = 1 /\ C > 0 /\ K > 0 /\ N > K
VARIABLE v
\* One tick gives both gates and the loop one turn. Workers only announce
\* readiness. Harvest, pumping the last items and actual delivery are local.
All == {"a", "b", "*"}
Cone == {"a", "b"}
Join(x,y) == IF "*" \in (x \cup y) THEN All ELSE x \cup y
Min(x,y) == IF x < y THEN x ELSE y
Drain == (N+K-1) \div K
Pimpl == G * (1 + Drain + 1)
\* Allow disposal of a revoked worker, serial SIF -> republish and the
\* worst case where all N items arrive with the last chunk.
B == A + 2*G + 2*C + Pimpl + G + C
Bounded == Mode \in {"bounded","closed","open"}
Open == v.index = 0
Settled == v.s = "done" /\ v.r = "done" /\ v.frames = N
Closed == Mode = "closed"
RFrontier == Open /\ v.s = "done"
SFrontier == Open /\ (Fault # "reverse" \/ v.r = "done")
Eventual == IF Closed THEN <>(v.sa /\ v.ra) ELSE <>[]Settled
Init ==
    v = [s |-> "pending", r |-> "pending", index |-> IF Mode="open" THEN 0 ELSE 2, age |-> 0,
         age0 |-> 0, sa |-> FALSE, ra |-> FALSE, gen |-> 0, watch |-> 0,
         scope |-> {"a"}, frozen |-> {}, want |-> {"a"},
         bumped |-> FALSE, stray |-> FALSE, stale |-> FALSE,
         unrelated |-> FALSE, clock |-> 0, parity |-> 0, wait |-> 0,
         q |-> 0, applied |-> 0, frames |-> 0, order |-> 0,
         decreased |-> FALSE, invalid |-> FALSE, early |-> FALSE,
         status |-> FALSE, tierAttempt |-> FALSE]
\* Limited environment: an extra seed or a promotion before dispatch.
Enlarge ==
    /\ v.r = "pending" /\ v.scope # All
    /\ \E x \in {{"b"}, All} :
       /\ Join(v.scope,x) # v.scope
       /\ v' = [v EXCEPT !.scope=Join(@,x), !.want=Join(@,x)]
Unrelated ==
    /\ ~v.unrelated /\ v.s = "running"
    /\ v' = [v EXCEPT !.unrelated=TRUE]
ReopenSif ==
    /\ ~v.bumped /\ v.s \in {"running","ready"}
    /\ v' = [v EXCEPT !.bumped=TRUE, !.clock=0, !.stray=TRUE, !.wait=0,
                !.s="pending", !.age=IF Fault="age" THEN 0 ELSE @]
Reopen ==
    /\ ~v.bumped /\ v.r \in {"running", "ready", "pump"}
    /\ v' = [v EXCEPT !.bumped=TRUE, !.clock=0, !.gen=@+1,
        !.watch=IF Fault="watch" THEN @ ELSE @+1,
        !.scope=IF Fault="carry" THEN {} ELSE Join(@,v.frozen),
        !.frozen={}, !.q=0, !.applied=0, !.r="pending",
        !.age=IF Fault="age" THEN 0 ELSE @,
        !.stray=v.r="running" \/ v.r="ready", !.wait=0]
\* Completion of a revoked physical worker never clears the live demand.
LegacyReady ==
    /\ v.stray
    /\ v' = [v EXCEPT !.stray=FALSE, !.wait=0, !.stale=Fault="stale",
                !.r=IF Fault="stale" THEN "done" ELSE @]
SReady ==
    /\ v.s="running"
    /\ v' = [v EXCEPT !.s="ready", !.wait=0]
RReady ==
    /\ v.r="running"
    /\ v' = [v EXCEPT !.r="ready", !.wait=0]
\* A baseline arriving after optimization at the same epoch must lose.
TierAttempt ==
    /\ v.r="done" /\ ~v.tierAttempt
    /\ LET next == 2*v.gen
           accept == IF Fault="tier" THEN next <= v.order ELSE next >= v.order
       IN v' = [v EXCEPT !.tierAttempt=TRUE, !.decreased=accept /\ next<v.order,
                        !.order=IF accept THEN next ELSE @]
Tick ==
    LET owed == v.s="running" \/ v.r="running" \/ v.stray
        sf == v.s="pending" /\ ~v.stray /\ (SFrontier \/ Fault="frontier")
        rf == v.r="pending" /\ ~v.stray /\ RFrontier /\ v.scope # {}
              /\ v.age>=A /\ Fault # "courtesy"
        harvest == v.r="ready" /\ Fault # "harvest"
        take == IF v.r="pump" /\ Fault # "pop" THEN Min(v.q,K) ELSE 0
        end == v.r="pump" /\ (v.q=take \/ Fault="final")
        write == v.r="write" /\ Fault # "publish"
        active == v.r # "done"
    IN /\ (~Bounded \/ ~owed \/ v.wait<C-1)
       /\ v' = [v EXCEPT
         !.parity=1-@,
         !.clock=IF Bounded /\ Open THEN Min(@+1,B+1) ELSE @,
         !.index=IF Closed \/ Open THEN @ ELSE @-1,
         !.wait=IF Bounded /\ owed THEN @+1 ELSE 0,
         !.age=Min(@+1,A), !.age0=Min(@+1,A+1),
         !.sa=@ \/ (v.s="pending" /\ ~SFrontier /\ v.age>=A /\ Fault # "alarm"),
         !.ra=@ \/ (v.r="pending" /\ ~RFrontier /\ v.age>=A /\ Fault # "alarm"),
         !.invalid=@ \/ (sf /\ ~Open) \/ (rf /\ ~RFrontier),
         !.s=CASE sf -> "running" [] v.s="ready" -> "done" [] OTHER -> @,
         !.r=CASE rf -> "running" [] harvest -> "pump" [] end -> "write"
               [] write -> "done" [] OTHER -> @,
         !.scope=IF rf THEN {} ELSE @,
         !.frozen=IF rf THEN v.scope ELSE @,
         !.gen=IF rf THEN @+1 ELSE @, !.watch=IF rf THEN v.gen+1 ELSE @,
         !.q=IF harvest THEN N ELSE @-take,
         !.applied=IF Fault="apply" THEN @ ELSE @+take,
         !.early=@ \/ (end /\ v.q>take),
         !.frames=IF write THEN v.applied ELSE @,
         !.order=IF write THEN 2*v.gen+1 ELSE @,
         !.status=~active \/ write \/ (Fault="status" /\ end)]
Next == Tick \/ SReady \/ RReady \/ LegacyReady \/ Reopen \/ ReopenSif \/ Unrelated \/ Enlarge \/ TierAttempt
Fairness == /\ (Fault="noTick" \/ WF_v(Tick))
            /\ (Fault="noReady" \/ WF_v(SReady))
            /\ WF_v(RReady) /\ WF_v(LegacyReady)
Spec == Init /\ [][Next]_v /\ Fairness
Frontier == ~v.invalid
Current == ~v.stale
Carry == Join(v.scope,v.frozen)=v.want /\ Join(v.want,v.want)=v.want
Oldest == v.age=Min(A,v.age0)
Watching == v.watch=v.gen
Monotone == ~v.decreased
OneFlight == ~(v.stray /\ v.r # "pending") /\ (v.s="done" \/ v.r="pending")
Queued == ~v.early
Service == v.r # "done" \/ v.frames = N
Status == ~v.status \/ Settled
Alarm == ~Closed \/ v.age0<=A \/ (v.ra /\ v.sa)
Deadline == ~Bounded \/ Closed \/ v.clock<=B \/ Settled
\* Existence via intentionally false invariants in separate cover runs.
NoUnion == v.scope # Cone
NoPromotion == v.frozen # All
NoReopen == ~v.stray
NoIrrelevant == ~(v.unrelated /\ Settled)
NoDelivery == ~Settled
NoStaleTier == ~v.tierAttempt
NoAlarm == ~(v.sa /\ v.ra)
NoReopenedDelivery == ~(v.bumped /\ v.gen=3 /\ Settled)
NoRecovery == ~(v.bumped /\ v.gen=1 /\ Settled)
======================================================================
