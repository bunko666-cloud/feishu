use crate::error::{FsError, FsResult};
use crate::fixed::Fixed;
use crate::model::{
    CashPoolZbaOutput, IntercompanyInvoiceInput, IntercompanyNettingOutput, NettingEntityPosition,
    NettingSettlement, NotionalBalanceInput, NotionalEntityRow, NotionalPoolInterestOutput,
    PoolAccountInput, ZbaAccountRow,
};
use std::collections::{BTreeMap, BTreeSet};

pub fn cash_pool_zba(
    accounts: &[PoolAccountInput],
    master_account: &str,
    target_balance: Fixed,
) -> FsResult<CashPoolZbaOutput> {
    if accounts.is_empty() {
        return Err(FsError::new("accounts must not be empty"));
    }
    let master = master_account.trim();
    if master.is_empty() {
        return Err(FsError::new("master_account must not be empty"));
    }

    let mut seen = BTreeSet::new();
    let mut has_master = false;
    let mut total_opening = Fixed::ZERO;
    for a in accounts {
        if a.account.trim().is_empty() {
            return Err(FsError::new("account identifier must not be empty"));
        }
        if !seen.insert(a.account.clone()) {
            return Err(FsError::new(format!("duplicate account '{}'", a.account)));
        }
        if a.account == master {
            has_master = true;
        }
        total_opening = total_opening.checked_add(a.balance)?;
    }
    if !has_master {
        return Err(FsError::new(format!(
            "master_account '{}' not found in accounts",
            master
        )));
    }

    let mut total_swept_in = Fixed::ZERO;
    let mut total_swept_out = Fixed::ZERO;
    let mut rows = Vec::with_capacity(accounts.len());
    let mut master_idx = 0usize;

    for (idx, a) in accounts.iter().enumerate() {
        if a.account == master {
            master_idx = idx;
            rows.push(ZbaAccountRow {
                account: a.account.clone(),
                is_master: true,
                opening_balance: a.balance,
                sweep_in: Fixed::ZERO,
                sweep_out: Fixed::ZERO,
                ending_balance: a.balance,
                intercompany_position: Fixed::ZERO,
            });
        } else {
            let delta = a.balance.checked_sub(target_balance)?;
            let (sweep_in, sweep_out) = if delta > Fixed::ZERO {
                (Fixed::ZERO, delta)
            } else if delta < Fixed::ZERO {
                (-delta, Fixed::ZERO)
            } else {
                (Fixed::ZERO, Fixed::ZERO)
            };
            total_swept_in = total_swept_in.checked_add(sweep_in)?;
            total_swept_out = total_swept_out.checked_add(sweep_out)?;
            // Positive IC position = sub-account lent cash to master (receivable from master)
            let ic_pos = sweep_out.checked_sub(sweep_in)?;
            rows.push(ZbaAccountRow {
                account: a.account.clone(),
                is_master: false,
                opening_balance: a.balance,
                sweep_in,
                sweep_out,
                ending_balance: target_balance,
                intercompany_position: ic_pos,
            });
        }
    }

    let master_net_sweep = total_swept_out.checked_sub(total_swept_in)?;
    let master_ending = rows[master_idx].opening_balance.checked_add(master_net_sweep)?;
    rows[master_idx].sweep_in = total_swept_out;
    rows[master_idx].sweep_out = total_swept_in;
    rows[master_idx].ending_balance = master_ending;
    rows[master_idx].intercompany_position = -master_net_sweep;

    let mut total_ending = Fixed::ZERO;
    let mut ic_sum = Fixed::ZERO;
    for r in &rows {
        total_ending = total_ending.checked_add(r.ending_balance)?;
        ic_sum = ic_sum.checked_add(r.intercompany_position)?;
    }

    let residual = total_ending.checked_sub(total_opening)?;
    let cash_conserved = residual.is_zero() && ic_sum.is_zero();

    Ok(CashPoolZbaOutput {
        master_account: master.to_string(),
        target_balance,
        total_opening_cash: total_opening,
        total_ending_cash: total_ending,
        total_swept_in,
        total_swept_out,
        master_ending_balance: master_ending,
        cash_conserved,
        conservation_residual: residual,
        accounts: rows,
    })
}

pub fn intercompany_netting(
    invoices: &[IntercompanyInvoiceInput],
    fx_rates: &BTreeMap<String, Fixed>,
    base_currency: &str,
) -> FsResult<IntercompanyNettingOutput> {
    if invoices.is_empty() {
        return Err(FsError::new("invoices must not be empty"));
    }
    let base = base_currency.trim().to_uppercase();
    if base.is_empty() {
        return Err(FsError::new("base_currency must not be empty"));
    }

    let mut rates_upper: BTreeMap<String, Fixed> = BTreeMap::new();
    for (k, &v) in fx_rates {
        if v <= Fixed::ZERO {
            return Err(FsError::new(format!("FX rate for '{}' must be positive", k)));
        }
        rates_upper.insert(k.trim().to_uppercase(), v);
    }
    rates_upper.entry(base.clone()).or_insert(Fixed::ONE);

    let mut receivables: BTreeMap<String, Fixed> = BTreeMap::new();
    let mut payables: BTreeMap<String, Fixed> = BTreeMap::new();
    let mut gross_volume = Fixed::ZERO;

    for (i, inv) in invoices.iter().enumerate() {
        if inv.from.trim().is_empty() || inv.to.trim().is_empty() {
            return Err(FsError::new(format!("invoice {} has empty entity name", i)));
        }
        if inv.from == inv.to {
            return Err(FsError::new(format!(
                "invoice {} has identical payer and payee '{}'",
                i, inv.from
            )));
        }
        if inv.amount <= Fixed::ZERO {
            return Err(FsError::new(format!("invoice {} amount must be positive", i)));
        }
        let ccy = inv.currency.trim().to_uppercase();
        let rate = *rates_upper
            .get(&ccy)
            .ok_or_else(|| FsError::new(format!("missing FX rate for currency '{}'", ccy)))?;
        let amt_base = inv.amount.checked_mul(rate)?;
        gross_volume = gross_volume.checked_add(amt_base)?;

        let p = payables.entry(inv.from.clone()).or_insert(Fixed::ZERO);
        *p = p.checked_add(amt_base)?;
        receivables.entry(inv.from.clone()).or_insert(Fixed::ZERO);

        let r = receivables.entry(inv.to.clone()).or_insert(Fixed::ZERO);
        *r = r.checked_add(amt_base)?;
        payables.entry(inv.to.clone()).or_insert(Fixed::ZERO);
    }

    let mut entity_positions = Vec::new();
    let mut payers: Vec<(String, Fixed)> = Vec::new();
    let mut receivers: Vec<(String, Fixed)> = Vec::new();
    let mut total_net_payables = Fixed::ZERO;
    let mut total_net_receivables = Fixed::ZERO;

    for (entity, &rec) in &receivables {
        let pay = *payables.get(entity).unwrap_or(&Fixed::ZERO);
        let net = rec.checked_sub(pay)?;
        entity_positions.push(NettingEntityPosition {
            entity: entity.clone(),
            gross_receivable_base: rec,
            gross_payable_base: pay,
            net_position_base: net,
        });
        if net < Fixed::ZERO {
            let owe = -net;
            total_net_payables = total_net_payables.checked_add(owe)?;
            payers.push((entity.clone(), owe));
        } else if net > Fixed::ZERO {
            total_net_receivables = total_net_receivables.checked_add(net)?;
            receivers.push((entity.clone(), net));
        }
    }

    let mut settlements = Vec::new();
    let mut pi = 0usize;
    let mut ri = 0usize;
    let mut net_volume = Fixed::ZERO;

    while pi < payers.len() && ri < receivers.len() {
        let transfer = payers[pi].1.min(receivers[ri].1);
        if transfer > Fixed::ZERO {
            settlements.push(NettingSettlement {
                from: payers[pi].0.clone(),
                to: receivers[ri].0.clone(),
                amount_base: transfer,
            });
            net_volume = net_volume.checked_add(transfer)?;
            payers[pi].1 = payers[pi].1.checked_sub(transfer)?;
            receivers[ri].1 = receivers[ri].1.checked_sub(transfer)?;
        }
        if payers[pi].1.is_zero() {
            pi += 1;
        }
        if receivers[ri].1.is_zero() {
            ri += 1;
        }
    }

    let gross_count = invoices.len();
    let net_count = settlements.len();
    let transfers_saved = gross_count.saturating_sub(net_count);
    let volume_saved = gross_volume.checked_sub(net_volume)?;
    let efficiency_pct = volume_saved
        .checked_mul(Fixed::HUNDRED)?
        .checked_div(gross_volume)?;

    let residual = total_net_receivables
        .checked_sub(total_net_payables)?
        .abs()
        .checked_add(net_volume.checked_sub(total_net_payables)?.abs())?;

    Ok(IntercompanyNettingOutput {
        base_currency: base,
        gross_transfers_count: gross_count,
        net_transfers_count: net_count,
        transfers_saved,
        gross_volume_base: gross_volume,
        net_volume_base: net_volume,
        volume_saved_base: volume_saved,
        netting_efficiency_pct: efficiency_pct,
        total_net_payables_base: total_net_payables,
        total_net_receivables_base: total_net_receivables,
        netting_conserved: residual.is_zero(),
        conservation_residual: residual,
        entity_positions,
        settlements,
    })
}

pub fn notional_pool_interest(
    balances: &[NotionalBalanceInput],
    credit_rate: Fixed,
    debit_rate: Fixed,
    pool_credit_rate: Fixed,
    pool_debit_rate: Fixed,
    days: Fixed,
) -> FsResult<NotionalPoolInterestOutput> {
    if balances.is_empty() {
        return Err(FsError::new("balances must not be empty"));
    }
    if days <= Fixed::ZERO {
        return Err(FsError::new("days must be strictly positive"));
    }
    if credit_rate.is_negative()
        || debit_rate.is_negative()
        || pool_credit_rate.is_negative()
        || pool_debit_rate.is_negative()
    {
        return Err(FsError::new("interest rates must be non-negative"));
    }
    if credit_rate > debit_rate || pool_credit_rate > pool_debit_rate {
        return Err(FsError::new("credit_rate must not exceed debit_rate"));
    }

    let year_days = Fixed::from_int(365);
    let mut pool_net_balance = Fixed::ZERO;
    let mut standalone_net_interest = Fixed::ZERO;
    let mut standalone_vec = Vec::with_capacity(balances.len());
    let mut total_abs_weight: i128 = 0;

    for b in balances {
        if b.entity.trim().is_empty() {
            return Err(FsError::new("entity name must not be empty"));
        }
        pool_net_balance = pool_net_balance.checked_add(b.balance)?;
        let rate = if b.balance >= Fixed::ZERO {
            credit_rate
        } else {
            debit_rate
        };
        let intr = b
            .balance
            .checked_mul(rate)?
            .checked_mul(days)?
            .checked_div(year_days)?;
        standalone_net_interest = standalone_net_interest.checked_add(intr)?;
        standalone_vec.push(intr);
        total_abs_weight = total_abs_weight
            .checked_add(b.balance.raw().abs())
            .ok_or_else(|| FsError::new("weight sum overflow"))?;
    }

    let pool_rate = if pool_net_balance >= Fixed::ZERO {
        pool_credit_rate
    } else {
        pool_debit_rate
    };
    let pool_net_interest = pool_net_balance
        .checked_mul(pool_rate)?
        .checked_mul(days)?
        .checked_div(year_days)?;
    let total_benefit = pool_net_interest.checked_sub(standalone_net_interest)?;

    // Largest Remainder Method (Hamilton apportionment) in exact i128 raw units (10^-6)
    let total_raw = total_benefit.raw();
    let sign = if total_raw < 0 { -1_i128 } else { 1_i128 };
    let abs_total = total_raw.abs();
    let n = balances.len();

    let mut alloc_raw = vec![0_i128; n];
    if abs_total > 0 {
        let weights: Vec<i128> = if total_abs_weight > 0 {
            balances.iter().map(|b| b.balance.raw().abs()).collect()
        } else {
            vec![1_i128; n]
        };
        let w_sum: i128 = weights.iter().sum();

        let mut floors = vec![0_i128; n];
        let mut remainders: Vec<(usize, i128)> = Vec::with_capacity(n);
        let mut floor_sum: i128 = 0;

        for (i, &w) in weights.iter().enumerate() {
            let num = abs_total
                .checked_mul(w)
                .ok_or_else(|| FsError::new("allocation numerator overflow"))?;
            let q = num / w_sum;
            let r = num % w_sum;
            floors[i] = q;
            floor_sum += q;
            remainders.push((i, r));
        }

        let mut left = abs_total - floor_sum;
        remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (idx, _) in remainders {
            if left <= 0 {
                break;
            }
            floors[idx] += 1;
            left -= 1;
        }

        for i in 0..n {
            alloc_raw[i] = floors[i] * sign;
        }
    }

    let mut entities = Vec::with_capacity(n);
    let mut allocated_sum = Fixed::ZERO;
    for i in 0..n {
        let benefit = Fixed::from_scaled(alloc_raw[i]);
        allocated_sum = allocated_sum.checked_add(benefit)?;
        let net_eff = standalone_vec[i].checked_add(benefit)?;
        entities.push(NotionalEntityRow {
            entity: balances[i].entity.clone(),
            balance: balances[i].balance,
            standalone_interest: standalone_vec[i],
            allocated_benefit: benefit,
            net_effective_interest: net_eff,
        });
    }

    let residual = allocated_sum.checked_sub(total_benefit)?;

    Ok(NotionalPoolInterestOutput {
        days,
        pool_net_balance,
        standalone_net_interest,
        pool_net_interest,
        total_interest_benefit: total_benefit,
        allocated_benefit_sum: allocated_sum,
        allocation_conserved: residual.is_zero(),
        allocation_residual: residual,
        entities,
    })
}
